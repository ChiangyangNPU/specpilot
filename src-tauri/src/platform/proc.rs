//! 跨平台进程树管理（02-design 4.3.5）：Unix 进程组 / Windows Job Object。
//! - `spawn_tree`：统一以新进程组（Unix）或 Job Object（Windows）启动并返回 `TreeChild`
//! - `terminate_tree`：Unix 先 `SIGTERM` 等宽限期再 `SIGKILL` 进程组；Windows 终止 Job
//! - `run_shell`：带超时的 shell 命令执行（超时杀进程树并返回错误）
//!
//! @author chiangyang

use std::path::Path;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};

#[cfg(windows)]
use process_wrap::tokio::JobObject;
#[cfg(unix)]
use process_wrap::tokio::ProcessGroup;

/// Windows：子进程不分配控制台窗口。GUI 进程启动 cmd / node / git 等控制台程序时默认会弹出黑窗。
///
/// @author chiangyang
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 包装后的子进程（Unix 进程组 / Windows Job Object）。
///
/// @author chiangyang
pub type TreeChild = Box<dyn ChildWrapper>;

/// 隐藏子进程的控制台窗口（Windows 设置 `CREATE_NO_WINDOW`；其他平台原样返回）。
///
/// @author chiangyang
#[cfg(windows)]
pub fn without_console(mut cmd: std::process::Command) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// 非 Windows 平台原样返回命令（无需隐藏控制台窗口）。
///
/// @author chiangyang
#[cfg(not(windows))]
pub fn without_console(cmd: std::process::Command) -> std::process::Command {
    cmd
}

/// 以进程树方式启动子进程（stdin/stdout/stderr 均为 piped）。
///
/// @author chiangyang
pub fn spawn_tree(
    program: &Path,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
) -> std::io::Result<TreeChild> {
    let mut command = CommandWrap::with_new(program.as_os_str(), |c| {
        c.args(args);
        c.current_dir(cwd);
        c.env_clear();
        for (k, v) in env {
            c.env(k, v);
        }
        c.stdin(Stdio::piped());
        c.stdout(Stdio::piped());
        c.stderr(Stdio::piped());
        #[cfg(windows)]
        c.creation_flags(CREATE_NO_WINDOW);
    });
    // 进程树隔离：Unix 让子进程成为新进程组组长，Windows 放入 Job Object
    #[cfg(unix)]
    {
        command.wrap(ProcessGroup::leader());
    }
    #[cfg(windows)]
    {
        command.wrap(JobObject);
    }
    command.wrap(KillOnDrop);
    command.spawn()
}

/// 终止整个进程树：Unix 先 SIGTERM 宽限再 SIGKILL；Windows 终止 Job Object。
/// 总会等待并回收子进程。
///
/// @author chiangyang
pub async fn terminate_tree(child: &mut TreeChild, grace: Duration) {
    #[cfg(unix)]
    {
        let _ = child.signal(libc::SIGTERM);
    }
    #[cfg(windows)]
    {
        let _ = child.start_kill();
    }
    let waited = tokio::time::timeout(grace, child.wait()).await;
    if waited.is_err() {
        let _ = child.start_kill();
        let _ = child.wait().await;
    }
}

/// 等待子进程退出；超时返回 `None`（调用方决定是否终止）。
///
/// @author chiangyang
pub async fn wait_timeout(child: &mut TreeChild, timeout: Duration) -> Option<ExitStatus> {
    tokio::time::timeout(timeout, child.wait())
        .await
        .ok()
        .and_then(|r| r.ok())
}

/// 命令执行结果：退出码与捕获的 stdout/stderr 文本。
///
/// @author chiangyang
#[derive(Debug)]
pub struct CommandOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// 带超时的命令执行（进程树隔离）；超时/启动失败返回错误字符串，超时会杀死整个进程树。
///
/// @author chiangyang
pub async fn run_command(
    program: &Path,
    args: &[String],
    cwd: &Path,
    env: &[(String, String)],
    timeout: Duration,
) -> Result<CommandOutput, String> {
    let mut child =
        spawn_tree(program, args, cwd, env).map_err(|e| format!("命令启动失败: {e}"))?;
    // 关闭 stdin，避免等待输入的命令挂起
    let _ = child.stdin().take();
    let mut stdout = child.stdout().take();
    let mut stderr = child.stderr().take();
    // 独立任务并发读取 stdout/stderr，避免管道缓冲区写满导致子进程阻塞
    let out_task = tokio::spawn(async move {
        use tokio::io::AsyncReadExt;
        let mut out = Vec::new();
        let mut err = Vec::new();
        if let Some(mut o) = stdout.take() {
            let _ = o.read_to_end(&mut out).await;
        }
        if let Some(mut e) = stderr.take() {
            let _ = e.read_to_end(&mut err).await;
        }
        (out, err)
    });

    match tokio::time::timeout(timeout, child.wait()).await {
        Err(_) => {
            terminate_tree(&mut child, Duration::from_millis(300)).await;
            out_task.abort();
            Err(format!("命令超时（{}s）", timeout.as_secs()))
        }
        Ok(Err(e)) => {
            out_task.abort();
            Err(format!("等待命令失败: {e}"))
        }
        Ok(Ok(status)) => {
            let (out, err) = out_task.await.unwrap_or_default();
            Ok(CommandOutput {
                exit_code: status.code().unwrap_or(-1),
                stdout: String::from_utf8_lossy(&out).to_string(),
                stderr: String::from_utf8_lossy(&err).to_string(),
            })
        }
    }
}

/// 通过系统 shell 执行命令（Unix `sh -c` / Windows `cmd /C`），带超时与进程树清理。
///
/// @author chiangyang
pub async fn run_shell(
    cmd: &str,
    cwd: &Path,
    env: &[(String, String)],
    timeout: Duration,
) -> Result<CommandOutput, String> {
    #[cfg(windows)]
    {
        let args = vec!["/C".to_string(), cmd.to_string()];
        run_command(Path::new("cmd"), &args, cwd, env, timeout).await
    }
    #[cfg(not(windows))]
    {
        let args = vec!["-c".to_string(), cmd.to_string()];
        run_command(Path::new("sh"), &args, cwd, env, timeout).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[tokio::test]
    async fn run_command_captures_output_and_exit_code() {
        let dir = tempfile::tempdir().unwrap();
        let args = vec![
            "-c".to_string(),
            "printf hi; printf err >&2; exit 3".to_string(),
        ];
        let out = run_command(
            Path::new("/bin/sh"),
            &args,
            dir.path(),
            &[],
            Duration::from_secs(5),
        )
        .await
        .unwrap();
        assert_eq!(out.exit_code, 3);
        assert_eq!(out.stdout, "hi");
        assert_eq!(out.stderr, "err");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn cancel_kills_process_group_within_two_seconds() {
        let dir = tempfile::tempdir().unwrap();
        let args = vec!["-c".to_string(), "sleep 30 & sleep 30".to_string()];
        let mut child = spawn_tree(Path::new("/bin/sh"), &args, dir.path(), &[]).unwrap();
        let pid = child.id().expect("child pid") as i32;
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert_eq!(
            unsafe { libc::killpg(pid, 0) },
            0,
            "process group alive before cancel"
        );

        let started = std::time::Instant::now();
        terminate_tree(&mut child, Duration::from_millis(300)).await;
        let elapsed = started.elapsed();
        assert!(elapsed < Duration::from_secs(2), "cancel took {elapsed:?}");
        assert_ne!(
            unsafe { libc::killpg(pid, 0) },
            0,
            "process group should be gone after cancel"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn timeout_kills_child_process_tree() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid.txt");
        let script = format!("echo $$ > '{}'; sleep 30", pid_file.display());
        let args = vec!["-c".to_string(), script];
        let started = std::time::Instant::now();
        let res = run_command(
            Path::new("/bin/sh"),
            &args,
            dir.path(),
            &[],
            Duration::from_millis(300),
        )
        .await;
        assert!(res.is_err(), "timeout should fail");
        assert!(res.unwrap_err().contains("超时"));
        assert!(started.elapsed() < Duration::from_secs(2));
        let pid: i32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // 进程已被杀并回收（kill 0 返回 ESRCH / EPERM 且不存在）
        let alive = std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        assert!(!alive, "child pid {pid} should be terminated after timeout");
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn timeout_kills_job_object_tree() {
        let dir = tempfile::tempdir().unwrap();
        // 直接用 ping.exe（30 次约 29s）；Windows 子进程需要 SystemRoot/PATH 才能正常运行
        let env = vec![
            (
                "SystemRoot".to_string(),
                std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string()),
            ),
            (
                "PATH".to_string(),
                std::env::var("PATH").unwrap_or_default(),
            ),
        ];
        let args = vec!["-n".to_string(), "30".to_string(), "127.0.0.1".to_string()];
        let started = std::time::Instant::now();
        let res = run_command(
            Path::new("ping"),
            &args,
            dir.path(),
            &env,
            Duration::from_millis(800),
        )
        .await;
        assert!(
            res.is_err(),
            "long-running ping should time out, got {res:?} after {:?}",
            started.elapsed()
        );
        assert!(res.unwrap_err().contains("超时"));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
