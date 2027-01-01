//! 应用状态：app 数据目录 + SQLite 存储 + 活动对话进程表。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::{Arc, Mutex};

use crate::pipeline::engine::RunCommand;
use crate::platform::proc::TreeChild;
use crate::store::Store;
use crate::terminal::TerminalSession;
use crate::workspace::watch::WorkspaceWatcher;

pub type RunCmdTx = tokio::sync::mpsc::UnboundedSender<RunCommand>;
pub type TerminalMap = Arc<Mutex<HashMap<String, Arc<TerminalSession>>>>;

/// 一个进行中的对话回合（用于停止/取消）。
pub struct ActiveChat {
    pub child: Arc<tokio::sync::Mutex<TreeChild>>,
    pub cancelled: Arc<AtomicBool>,
}

/// 可跨任务克隆的句柄（异步任务里使用）。
#[derive(Clone)]
pub struct AppHandleState {
    pub store: Arc<Mutex<Store>>,
    pub active_chats: Arc<Mutex<HashMap<i64, ActiveChat>>>,
    pub active_runs: Arc<Mutex<HashMap<String, RunCmdTx>>>,
    pub terminals: TerminalMap,
    pub running_count: Arc<AtomicUsize>,
}

pub struct AppState {
    pub data_dir: PathBuf,
    pub store: Arc<Mutex<Store>>,
    pub active_chats: Arc<Mutex<HashMap<i64, ActiveChat>>>,
    pub active_runs: Arc<Mutex<HashMap<String, RunCmdTx>>>,
    pub terminals: TerminalMap,
    pub running_count: Arc<AtomicUsize>,
    pub watchers: Arc<Mutex<HashMap<i64, WorkspaceWatcher>>>,
}

/// 应用数据目录：macOS `~/Library/Application Support/SpecPilot`；
/// Windows `%APPDATA%\\SpecPilot`；其他 `~/.local/share/SpecPilot`。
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
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("SpecPilot");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".local/share/SpecPilot");
    }
    std::env::temp_dir().join("SpecPilot")
}

impl AppState {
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
