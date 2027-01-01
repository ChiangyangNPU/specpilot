//! 应用状态：app 数据目录 + SQLite 存储 + 活动对话进程表。
//!
//! @author chiangyang

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::{Arc, Mutex};

use crate::pipeline::engine::RunCommand;
use crate::platform::proc::TreeChild;
use crate::store::Store;
use crate::terminal::TerminalSession;
use crate::workspace::watch::WorkspaceWatcher;

/// 向运行 actor 下达控制命令的发送端（`active_runs` 的值类型；`Start` / `Cancel` 等经此传递）。
///
/// @author chiangyang
pub type RunCmdTx = tokio::sync::mpsc::UnboundedSender<RunCommand>;
/// 终端表：terminalKey → 会话句柄；`AppState` 与 `AppHandleState` 共享同一张表。
///
/// @author chiangyang
pub type TerminalMap = Arc<Mutex<HashMap<String, Arc<TerminalSession>>>>;

/// 一个进行中的对话回合（用于停止/取消）。
///
/// @author chiangyang
pub struct ActiveChat {
    /// Agent 子进程树句柄：以独立进程组 / Job Object 启动，stop 时整树终止。
    pub child: Arc<tokio::sync::Mutex<TreeChild>>,
    /// 取消标志：`stop_message` 置位后，读循环与收尾逻辑据此把回合标为 stopped 而非 error。
    pub cancelled: Arc<AtomicBool>,
}

/// 可跨任务克隆的句柄（异步任务里使用）。
///
/// @author chiangyang
#[derive(Clone)]
pub struct AppHandleState {
    /// SQLite 存储句柄（与 `AppState` 共享同一把锁）。
    pub store: Arc<Mutex<Store>>,
    /// assistant 消息 id → 进行中的对话回合。
    pub active_chats: Arc<Mutex<HashMap<i64, ActiveChat>>>,
    /// run id → 运行 actor 的命令发送端。
    pub active_runs: Arc<Mutex<HashMap<String, RunCmdTx>>>,
    /// 终端表（与 `AppState` 共享）。
    pub terminals: TerminalMap,
    /// 正在执行的运行数（原子计数）；达到并发上限的新运行保持 queued，轮询此值等待。
    pub running_count: Arc<AtomicUsize>,
}

/// Tauri 托管的应用状态：`setup` 阶段 `manage`，命令经 `app.state::<AppState>()` 取用。
///
/// @author chiangyang
pub struct AppState {
    /// 应用数据目录：SQLite 与运行日志等均在其下。
    pub data_dir: PathBuf,
    /// SQLite 存储句柄。
    pub store: Arc<Mutex<Store>>,
    /// assistant 消息 id → 进行中的对话回合。
    pub active_chats: Arc<Mutex<HashMap<i64, ActiveChat>>>,
    /// run id → 运行 actor 的命令发送端。
    pub active_runs: Arc<Mutex<HashMap<String, RunCmdTx>>>,
    /// 终端表。
    pub terminals: TerminalMap,
    /// 正在执行的运行数（原子计数）；达到并发上限的新运行保持 queued，轮询此值等待。
    pub running_count: Arc<AtomicUsize>,
    /// 项目 id → 工作区文件变更监听器。
    pub watchers: Arc<Mutex<HashMap<i64, WorkspaceWatcher>>>,
}

/// 应用数据目录：macOS `~/Library/Application Support/SpecPilot`；
/// Windows `%APPDATA%\\SpecPilot`；其他 `~/.local/share/SpecPilot`。
///
/// @author chiangyang
pub fn default_data_dir() -> PathBuf {
    // 测试/冷启动打点可显式指定数据目录（避免污染用户数据）
    if let Ok(dir) = std::env::var("SPECPILOT_DATA_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join("Library/Application Support/SpecPilot");
        }
    }
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("SpecPilot");
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            return PathBuf::from(profile).join("AppData/Roaming/SpecPilot");
        }
    }
    // 其余平台（Linux 等）：按 XDG 数据目录约定，再退回 ~/.local/share，最后才落到临时目录
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("SpecPilot");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".local/share/SpecPilot");
    }
    std::env::temp_dir().join("SpecPilot")
}

impl AppState {
    /// 打开（必要时创建）数据目录并初始化存储，同时做启动恢复：把上次退出遗留的 queued/running 运行
    /// 标为 interrupted、遗留的 pending/streaming 消息标为 error(INTERRUPTED)。目录不可写或数据库打不开时
    /// 返回 Err(描述)。
    ///
    /// @author chiangyang
    pub fn open(data_dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
        let store = Store::open(&data_dir.join("specpilot.db")).map_err(|e| e.message)?;
        // 启动恢复：上次退出时遗留的 queued/running 运行标为 interrupted（可在 UI 从断点续跑）
        let _ = store.recover_interrupted_runs();
        let _ = store.recover_messages();
        Ok(Self {
            data_dir: data_dir.to_path_buf(),
            store: Arc::new(Mutex::new(store)),
            active_chats: Arc::new(Mutex::new(HashMap::new())),
            active_runs: Arc::new(Mutex::new(HashMap::new())),
            terminals: Arc::new(Mutex::new(HashMap::new())),
            running_count: Arc::new(AtomicUsize::new(0)),
            watchers: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    /// 用默认数据目录打开；失败（目录不可写 / 数据库打不开）时退回临时目录重试。
    /// 临时目录也不可用时 panic（已无更安全的落点）。
    ///
    /// @author chiangyang
    pub fn new_default() -> Self {
        let dir = default_data_dir();
        match Self::open(&dir) {
            Ok(s) => s,
            Err(_) => {
                let fallback = std::env::temp_dir().join("SpecPilot");
                Self::open(&fallback).expect("fallback data dir must be writable")
            }
        }
    }

    /// 派生可跨任务克隆的 `AppHandleState`：共享同一份 store / 对话表 / 运行表 / 终端表 / 计数器（不含 watchers）。
    ///
    /// @author chiangyang
    pub fn clone_handle(&self) -> AppHandleState {
        AppHandleState {
            store: self.store.clone(),
            active_chats: self.active_chats.clone(),
            active_runs: self.active_runs.clone(),
            terminals: self.terminals.clone(),
            running_count: self.running_count.clone(),
        }
    }
}
