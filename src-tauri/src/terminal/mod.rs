//! 内置终端：portable-pty 封装（读取线程 + 写入句柄 + resize + 清理）。

use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};

pub struct TerminalSession {
    pub master: Arc<Mutex<Box<dyn MasterPty + Send>>>,
    pub writer: Arc<Mutex<Box<dyn Write + Send>>>,
    pub child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
}

impl TerminalSession {
    pub fn write(&self, data: &[u8]) -> Result<(), String> {
        let mut w = self.writer.lock().map_err(|_| "writer lock".to_string())?;
        w.write_all(data).map_err(|e| e.to_string())?;
        let _ = w.flush();
        Ok(())
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), String> {
        let m = self.master.lock().map_err(|_| "master lock".to_string())?;
        m.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| e.to_string())
    }

    pub fn kill(&self) {
        if let Ok(mut c) = self.child.lock() {
            #[cfg(unix)]
            if let Some(pid) = c.process_id() {
                // portable-pty 的 unix 子进程是会话/进程组首进程：杀整组（shell 及子进程）
                unsafe {
                    libc::killpg(pid as i32, libc::SIGTERM);
                }
                std::thread::sleep(std::time::Duration::from_millis(150));
                unsafe {
                    libc::killpg(pid as i32, libc::SIGKILL);
                }
            }
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    pub fn process_id(&self) -> Option<u32> {
        self.child.lock().ok().and_then(|c| c.process_id())
    }
}

/// 启动一个 pty 终端；`on_output` 在读取线程中回调（字节块）。
pub fn spawn_terminal<F, G>(
    program: &str,
    args: &[String],
    cwd: &Path,
    cols: u16,
    rows: u16,
    mut on_output: F,
    on_closed: G,
) -> Result<TerminalSession, String>
where
    F: FnMut(Vec<u8>) + Send + 'static,
    G: FnOnce(String) + Send + 'static,
{
    let pty = native_pty_system();
    let pair = pty
        .openpty(PtySize {
            rows: rows.max(1),
            cols: cols.max(1),
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| e.to_string())?;
    let mut cmd = CommandBuilder::new(program);
    for a in args {
        cmd.arg(a);
    }
    cmd.cwd(cwd);
    let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
    drop(pair.slave);

    let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
    let master = pair.master;

    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => on_output(buf[..n].to_vec()),
            }
        }
        on_closed("eof".to_string());
    });

    Ok(TerminalSession {
        master: Arc::new(Mutex::new(master)),
        writer: Arc::new(Mutex::new(writer)),
        child: Arc::new(Mutex::new(child)),
    })
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn pty_echoes_command_output_and_closes() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel::<String>();
        let tx_out = tx.clone();
        let session = spawn_terminal(
            "/bin/sh",
            &["-c".to_string(), "pwd; echo hello; exit".to_string()],
            dir.path(),
            80,
            24,
            move |bytes| {
                let _ = tx_out.send(String::from_utf8_lossy(&bytes).to_string());
            },
            move |reason| {
                let _ = tx.send(format!("CLOSED:{reason}"));
            },
        )
        .expect("spawn pty");
        let mut all = String::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(chunk) => {
                    all.push_str(&chunk);
                    if chunk.starts_with("CLOSED:") {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => break,
            }
        }
        let _ = session.write(b"");
        session.kill();
        let canon = dir.path().canonicalize().unwrap();
        let canon_str = canon.to_string_lossy().to_string();
        let trimmed = canon_str.trim_end_matches('/').to_string();
        assert!(
            all.contains(trimmed.trim_end_matches('/'))
                || all.contains(dir.path().to_string_lossy().as_ref()),
            "expected pwd output in {all:?}"
        );
        assert!(all.contains("hello"), "expected hello in {all:?}");
        assert!(all.contains("CLOSED:"), "expected closed event in {all:?}");
    }

    #[cfg(unix)]
    #[test]
    fn kill_terminates_process_group() {
        use std::time::{Duration, Instant};
        let dir = tempfile::tempdir().unwrap();
        let session = spawn_terminal(
            "/bin/sh",
            &["-c".to_string(), "sleep 30 & sleep 30 & wait".to_string()],
            dir.path(),
            80,
            24,
            |_| {},
            |_| {},
        )
        .unwrap();
        let pid = session.process_id().expect("pid") as i32;
        std::thread::sleep(Duration::from_millis(150));
        session.kill();
        let mut gone = false;
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            let alive = unsafe { libc::kill(pid, 0) } == 0;
            if !alive {
                gone = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(gone, "process group should be gone after kill");
    }
}
