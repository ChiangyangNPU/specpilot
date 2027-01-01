//! 文件监听：notify 递归监听 + 200ms 合并，回调相对路径列表。
//!
//! @author chiangyang

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

/// 持有 watcher 句柄；drop 时停止监听。
///
/// @author chiangyang
pub struct WorkspaceWatcher {
    /// 持有系统 watcher 以维持监听，drop 即停止。
    _watcher: RecommendedWatcher,
}

/// 启动对 `root` 的递归监听；变更在 ~200ms 静默后合并回调（去重、相对 root 的 `/` 路径）。
///
/// @author chiangyang
pub fn spawn_watcher<F>(root: &Path, on_changes: F) -> Result<WorkspaceWatcher, String>
where
    F: Fn(Vec<String>) + Send + 'static,
{
    let (tx, rx) = channel::<notify::Event>();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            let _ = tx.send(ev);
        }
    })
    .map_err(|e| e.to_string())?;
    watcher
        .watch(root, RecursiveMode::Recursive)
        .map_err(|e| e.to_string())?;
    let root: PathBuf = root.to_path_buf();
    std::thread::spawn(move || {
        let mut pending: Vec<String> = Vec::new();
        let mut last_event = std::time::Instant::now();
        loop {
            // 去抖：只在 200ms 静默窗口结束（或达到批量上限）时回调一批变更
            let timeout = if pending.is_empty() {
                Duration::from_millis(200)
            } else {
                let elapsed = last_event.elapsed();
                if elapsed >= Duration::from_millis(200) {
                    on_changes(std::mem::take(&mut pending));
                    Duration::from_millis(200)
                } else {
                    Duration::from_millis(200) - elapsed
                }
            };
            match rx.recv_timeout(timeout) {
                Ok(ev) => {
                    for p in ev.paths {
                        if let Ok(rel) = p.strip_prefix(&root) {
                            let s = rel.to_string_lossy().replace('\\', "/");
                            if !s.is_empty() && !pending.contains(&s) {
                                pending.push(s);
                            }
                        }
                    }
                    last_event = std::time::Instant::now();
                    // 事件持续涌入时达到批量上限立即冲刷，避免 pending 无界增长
                    if pending.len() >= 64 {
                        on_changes(std::mem::take(&mut pending));
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    if !pending.is_empty() && last_event.elapsed() >= Duration::from_millis(200) {
                        on_changes(std::mem::take(&mut pending));
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    // watcher 被 drop 导致发送端断开：冲刷剩余变更后退出线程
                    if !pending.is_empty() {
                        on_changes(pending);
                    }
                    break;
                }
            }
        }
    });
    Ok(WorkspaceWatcher { _watcher: watcher })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    #[test]
    fn watcher_reports_changes_with_debounce() {
        let dir = tempfile::tempdir().unwrap();
        let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let seen_cb = seen.clone();
        let _watcher = spawn_watcher(dir.path(), move |changes| {
            let mut guard = seen_cb.lock().unwrap();
            guard.extend(changes);
        })
        .unwrap();
        // 给 FSEvents/notify 一点注册时间
        std::thread::sleep(Duration::from_millis(150));
        std::fs::write(dir.path().join("a.txt"), "hello").unwrap();
        let mut found = false;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if seen.lock().unwrap().iter().any(|p| p.contains("a.txt")) {
                found = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(
            found,
            "watcher should report a.txt: {:?}",
            seen.lock().unwrap()
        );
    }
}
