//! SQLite 存储层：项目、设置（最小可用切片；其余表按 02-design 6.2 在后续任务补齐）。
//!
//! @author chiangyang

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult, ErrorCode};

/// `projects` 表行：一个打开过的项目目录。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectRow {
    /// 自增主键。
    pub id: i64,
    /// 项目根目录路径，全表唯一；`upsert_project` 以它作为冲突键。
    pub path: String,
    /// 显示名称。
    pub name: String,
    /// 最近打开时间，Unix 毫秒；`upsert_project` 保证其全局单调递增以稳定排序。
    pub last_opened_at: Option<i64>,
    /// 构建命令；未配置为 `None`。
    pub commands_build: Option<String>,
    /// lint 命令；未配置为 `None`。
    pub commands_lint: Option<String>,
    /// 测试命令；未配置为 `None`。
    pub commands_test: Option<String>,
}

/// `chat_sessions` 表行：一个对话会话。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatSessionRow {
    /// 主键，UUID v4 字符串（由 `create_session` 生成）。
    pub id: String,
    /// 所属项目，对应 `projects.id`。
    pub project_id: i64,
    /// 使用的 agent 标识（如 `claude` / `codex` / `deepseek`）。
    pub agent_id: String,
    /// CLI 侧的会话 ID，供续聊时回传；首轮对话前为 `None`。
    pub cli_session_id: Option<String>,
    /// 会话标题。
    pub title: String,
    /// 创建时间，Unix 毫秒。
    pub created_at: i64,
}

/// `chat_messages` 表行：会话中的一条消息。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessageRow {
    /// 自增主键。
    pub id: i64,
    /// 所属会话，对应 `chat_sessions.id`。
    pub session_id: String,
    /// 角色：`user` / `assistant`。
    pub role: String,
    /// 消息正文。
    pub content: String,
    /// 状态：`pending` / `streaming` 进行中，`done` / `stopped` 已结束，`error` 失败。
    pub status: String,
    /// 失败时的错误码（如 `INTERRUPTED` / `AGENT_NOT_FOUND`），其余为 `None`。
    pub error_code: Option<String>,
    /// 预留列：产生该消息的 agent 进程运行 ID；现有写入路径均不填充，读出为 `None`。
    pub process_run_id: Option<String>,
    /// 创建时间，Unix 毫秒。
    pub created_at: i64,
}

/// 全部建表语句（幂等 `IF NOT EXISTS`），`Store::open` / `open_in_memory` 时执行。
/// 各表时间列（`*_at` / `ts`）一律存 Unix 毫秒，`duration_ms` 存耗时毫秒。
///
/// @author chiangyang
const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS projects (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    path TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    last_opened_at INTEGER,
    commands_build TEXT,
    commands_lint TEXT,
    commands_test TEXT
);
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS chat_sessions (
    id TEXT PRIMARY KEY,
    project_id INTEGER NOT NULL,
    agent_id TEXT NOT NULL,
    cli_session_id TEXT,
    title TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS chat_messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    role TEXT NOT NULL,
    content TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'done',
    error_code TEXT,
    process_run_id TEXT,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS runs (
    id TEXT PRIMARY KEY,
    project_id INTEGER NOT NULL,
    requirement TEXT NOT NULL,
    title TEXT NOT NULL,
    pipeline_id TEXT NOT NULL,
    agent_id TEXT NOT NULL,
    model TEXT,
    permission TEXT NOT NULL,
    status TEXT NOT NULL,
    state_json TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS gate_results (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id TEXT NOT NULL,
    stage_id TEXT NOT NULL,
    attempt INTEGER NOT NULL,
    gate_kind TEXT NOT NULL,
    passed INTEGER NOT NULL,
    problems_json TEXT NOT NULL,
    skipped_code TEXT,
    created_at INTEGER NOT NULL,
    duration_ms INTEGER
);
CREATE TABLE IF NOT EXISTS run_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id TEXT NOT NULL,
    ts INTEGER NOT NULL,
    kind TEXT NOT NULL,
    payload_json TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS command_runs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id TEXT NOT NULL,
    stage_id TEXT NOT NULL,
    command TEXT NOT NULL,
    cwd TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    finished_at INTEGER,
    exit_code INTEGER,
    duration_ms INTEGER,
    skipped_code TEXT,
    output TEXT NOT NULL DEFAULT ''
);
"#;

/// 当前 Unix 毫秒时间戳；系统时钟早于 1970 时返回 0。
///
/// @author chiangyang
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// SQLite 存储句柄：独占一个连接，调用方用互斥锁串行化访问。
///
/// @author chiangyang
pub struct Store {
    /// 底层连接；打开时已尽量设为 WAL 并带 5 秒 busy_timeout。
    conn: Connection,
}

impl Store {
    /// 打开（或新建）指定路径的数据库：自动创建父目录，库文件损坏时先备份再重建，
    /// 最后执行 `SCHEMA` 建表。父目录创建、连接或建表失败时返回错误。
    ///
    /// @author chiangyang
    pub fn open(db_path: &Path) -> AppResult<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // 损坏检测：quick_check 失败 → 备份原文件为 .bak-<ts> 后重建新库（不清空原文件）
        if db_path.exists() {
            // 打不开或 quick_check 结果不为 ok 都视为损坏
            let check = Connection::open(db_path)
                .and_then(|c| c.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0)));
            let ok = matches!(&check, Ok(s) if s == "ok");
            if !ok {
                // 原文件改名保留以便人工找回，WAL / SHM 伴随文件一并清掉
                let backup = db_path.with_extension(format!("db.bak-{}", now_ms()));
                let _ = std::fs::rename(db_path, &backup);
                let _ = std::fs::remove_file(db_path.with_extension("db-wal"));
                let _ = std::fs::remove_file(db_path.with_extension("db-shm"));
            }
        }
        let conn = Connection::open(db_path).map_err(db_err)?;
        // PRAGMA 设置失败可容忍（如文件系统不支持 WAL），不阻断启动
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        let _ = conn.busy_timeout(std::time::Duration::from_millis(5000));
        conn.execute_batch(SCHEMA).map_err(db_err)?;
        Ok(Self { conn })
    }

    /// 打开内存数据库并建表：不做损坏检测与 PRAGMA 设置，供单测使用。
    ///
    /// @author chiangyang
    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory().map_err(db_err)?;
        conn.execute_batch(SCHEMA).map_err(db_err)?;
        Ok(Self { conn })
    }

    /// 列出全部项目：最近打开的在前，从未打开的（`last_opened_at` 为空）排在最后。
    ///
    /// @author chiangyang
    pub fn list_projects(&self) -> AppResult<Vec<ProjectRow>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, path, name, last_opened_at, commands_build, commands_lint, commands_test FROM projects ORDER BY (last_opened_at IS NULL), last_opened_at DESC, id ASC")
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(ProjectRow {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    name: r.get(2)?,
                    last_opened_at: r.get(3)?,
                    commands_build: r.get(4)?,
                    commands_lint: r.get(5)?,
                    commands_test: r.get(6)?,
                })
            })
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// 按 ID 取项目；不存在返回 `None`。
    ///
    /// @author chiangyang
    pub fn get_project(&self, id: i64) -> AppResult<Option<ProjectRow>> {
        self.conn
            .query_row(
                "SELECT id, path, name, last_opened_at, commands_build, commands_lint, commands_test FROM projects WHERE id = ?1",
                params![id],
                |r| {
                    Ok(ProjectRow {
                        id: r.get(0)?,
                        path: r.get(1)?,
                        name: r.get(2)?,
                        last_opened_at: r.get(3)?,
                        commands_build: r.get(4)?,
                        commands_lint: r.get(5)?,
                        commands_test: r.get(6)?,
                    })
                },
            )
            .optional()
            .map_err(db_err)
    }

    /// 打开或加入最近项目，并更新 last_opened_at。
    /// 返回插入或更新后的完整项目行。
    ///
    /// @author chiangyang
    pub fn upsert_project(&self, path: &str, name: &str) -> AppResult<ProjectRow> {
        // 单调递增：同一毫秒内连续打开也能区分先后顺序
        let prev_max: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(last_opened_at), 0) FROM projects",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let now = now_ms().max(prev_max + 1);
        // 以 path 为冲突键：已存在则只更新名称与打开时间，命令配置保持不变
        self.conn
            .execute(
                "INSERT INTO projects(path, name, last_opened_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(path) DO UPDATE SET name = excluded.name, last_opened_at = excluded.last_opened_at",
                params![path, name, now],
            )
            .map_err(db_err)?;
        self.conn
            .query_row(
                "SELECT id, path, name, last_opened_at, commands_build, commands_lint, commands_test FROM projects WHERE path = ?1",
                params![path],
                |r| {
                    Ok(ProjectRow {
                        id: r.get(0)?,
                        path: r.get(1)?,
                        name: r.get(2)?,
                        last_opened_at: r.get(3)?,
                        commands_build: r.get(4)?,
                        commands_lint: r.get(5)?,
                        commands_test: r.get(6)?,
                    })
                },
            )
            .map_err(db_err)
    }

    /// 按 ID 删除项目；项目不存在时报 `ProjectNotFound`。
    ///
    /// @author chiangyang
    pub fn remove_project(&self, id: i64) -> AppResult<()> {
        let changed = self
            .conn
            .execute("DELETE FROM projects WHERE id = ?1", params![id])
            .map_err(db_err)?;
        if changed == 0 {
            return Err(AppError::new(
                ErrorCode::ProjectNotFound,
                format!("project not found: {id}"),
            ));
        }
        Ok(())
    }

    /// 整体覆盖项目的构建 / lint / 测试命令（传 `None` 即清空该项）；
    /// 项目不存在时报 `ProjectNotFound`。
    ///
    /// @author chiangyang
    pub fn set_project_commands(
        &self,
        id: i64,
        build: Option<&str>,
        lint: Option<&str>,
        test: Option<&str>,
    ) -> AppResult<()> {
        let changed = self
            .conn
            .execute(
                "UPDATE projects SET commands_build = ?1, commands_lint = ?2, commands_test = ?3 WHERE id = ?4",
                params![build, lint, test, id],
            )
            .map_err(db_err)?;
        if changed == 0 {
            return Err(AppError::new(
                ErrorCode::ProjectNotFound,
                format!("project not found: {id}"),
            ));
        }
        Ok(())
    }

    /// 按键读取设置值；不存在返回 `None`。
    ///
    /// @author chiangyang
    pub fn get_setting(&self, key: &str) -> AppResult<Option<String>> {
        self.conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)
    }

    /// 按键写入设置值，已存在则覆盖。
    ///
    /// @author chiangyang
    pub fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO settings(key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(db_err)?;
        Ok(())
    }

    // ---------- 对话会话与消息 ----------
    /// 新建对话会话：ID 为新生成的 UUID v4，`cli_session_id` 初始为 `None`；返回完整会话行。
    ///
    /// @author chiangyang
    pub fn create_session(
        &self,
        project_id: i64,
        agent_id: &str,
        title: &str,
    ) -> AppResult<ChatSessionRow> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = now_ms();
        self.conn
            .execute(
                "INSERT INTO chat_sessions(id, project_id, agent_id, cli_session_id, title, created_at) VALUES (?1, ?2, ?3, NULL, ?4, ?5)",
                params![id, project_id, agent_id, title, now],
            )
            .map_err(db_err)?;
        Ok(ChatSessionRow {
            id,
            project_id,
            agent_id: agent_id.to_string(),
            cli_session_id: None,
            title: title.to_string(),
            created_at: now,
        })
    }

    /// 列出项目的会话（创建时间倒序），每项附带该会话的消息数。
    ///
    /// @author chiangyang
    pub fn list_sessions(&self, project_id: i64) -> AppResult<Vec<(ChatSessionRow, i64)>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT s.id, s.project_id, s.agent_id, s.cli_session_id, s.title, s.created_at,
                        (SELECT COUNT(*) FROM chat_messages m WHERE m.session_id = s.id)
                 FROM chat_sessions s WHERE s.project_id = ?1 ORDER BY s.created_at DESC",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![project_id], |r| {
                Ok((
                    ChatSessionRow {
                        id: r.get(0)?,
                        project_id: r.get(1)?,
                        agent_id: r.get(2)?,
                        cli_session_id: r.get(3)?,
                        title: r.get(4)?,
                        created_at: r.get(5)?,
                    },
                    r.get::<_, i64>(6)?,
                ))
            })
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// 按会话 ID 取会话；不存在返回 `None`。
    ///
    /// @author chiangyang
    pub fn get_session(&self, session_id: &str) -> AppResult<Option<ChatSessionRow>> {
        self.conn
            .query_row(
                "SELECT id, project_id, agent_id, cli_session_id, title, created_at FROM chat_sessions WHERE id = ?1",
                params![session_id],
                |r| {
                    Ok(ChatSessionRow {
                        id: r.get(0)?,
                        project_id: r.get(1)?,
                        agent_id: r.get(2)?,
                        cli_session_id: r.get(3)?,
                        title: r.get(4)?,
                        created_at: r.get(5)?,
                    })
                },
            )
            .optional()
            .map_err(db_err)
    }

    /// 回填 CLI 侧会话 ID，供后续续聊复用同一 CLI 会话。
    ///
    /// @author chiangyang
    pub fn set_cli_session_id(&self, session_id: &str, cli_session_id: &str) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE chat_sessions SET cli_session_id = ?1 WHERE id = ?2",
                params![cli_session_id, session_id],
            )
            .map_err(db_err)?;
        Ok(())
    }

    /// 插入一条消息（`created_at` 取当前时间），返回自增 ID。
    ///
    /// @author chiangyang
    pub fn insert_message(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        status: &str,
    ) -> AppResult<i64> {
        let now = now_ms();
        self.conn
            .execute(
                "INSERT INTO chat_messages(session_id, role, content, status, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![session_id, role, content, status, now],
            )
            .map_err(db_err)?;
        Ok(self.conn.last_insert_rowid())
    }

    /// 更新消息的正文、状态与错误码。
    ///
    /// @author chiangyang
    pub fn update_message(
        &self,
        message_id: i64,
        content: &str,
        status: &str,
        error_code: Option<&str>,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE chat_messages SET content = ?1, status = ?2, error_code = ?3 WHERE id = ?4",
                params![content, status, error_code, message_id],
            )
            .map_err(db_err)?;
        Ok(())
    }

    /// 按插入顺序（ID 升序）列出会话的全部消息。
    ///
    /// @author chiangyang
    pub fn list_messages(&self, session_id: &str) -> AppResult<Vec<ChatMessageRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, session_id, role, content, status, error_code, process_run_id, created_at
                 FROM chat_messages WHERE session_id = ?1 ORDER BY id ASC",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![session_id], |r| {
                Ok(ChatMessageRow {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    role: r.get(2)?,
                    content: r.get(3)?,
                    status: r.get(4)?,
                    error_code: r.get(5)?,
                    process_run_id: r.get(6)?,
                    created_at: r.get(7)?,
                })
            })
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// 删除会话及其全部消息；会话不存在时报 `SessionNotFound`。
    ///
    /// @author chiangyang
    pub fn delete_session(&self, session_id: &str) -> AppResult<()> {
        let changed = self
            .conn
            .execute(
                "DELETE FROM chat_sessions WHERE id = ?1",
                params![session_id],
            )
            .map_err(db_err)?;
        if changed == 0 {
            return Err(AppError::new(
                ErrorCode::SessionNotFound,
                format!("session not found: {session_id}"),
            ));
        }
        self.conn
            .execute(
                "DELETE FROM chat_messages WHERE session_id = ?1",
                params![session_id],
            )
            .map_err(db_err)?;
        Ok(())
    }
}

/// 把 rusqlite 错误统一包装为 `InternalError`（信息前缀 `db error`）。
///
/// @author chiangyang
fn db_err(e: rusqlite::Error) -> AppError {
    AppError::new(ErrorCode::InternalError, format!("db error: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_crud_and_order() {
        let store = Store::open_in_memory().unwrap();
        let a = store.upsert_project("/tmp/a", "a").unwrap();
        let b = store.upsert_project("/tmp/b", "b").unwrap();
        let list = store.list_projects().unwrap();
        // b 最近打开 → 在前
        assert_eq!(list[0].path, "/tmp/b");
        assert_eq!(list.len(), 2);
        // 再次打开 a → a 到最前
        store.upsert_project("/tmp/a", "a").unwrap();
        let list = store.list_projects().unwrap();
        assert_eq!(list[0].path, "/tmp/a");
        assert_eq!(list[0].id, a.id);
        assert_eq!(b.path, "/tmp/b");

        store.set_project_commands(a.id, None, None, None).unwrap();
        let got = store.get_project(a.id).unwrap().unwrap();
        assert_eq!(got.commands_build, None);

        store.remove_project(a.id).unwrap();
        assert_eq!(
            store.remove_project(a.id).unwrap_err().code,
            ErrorCode::ProjectNotFound
        );
        assert_eq!(store.list_projects().unwrap().len(), 1);
    }

    #[test]
    fn settings_roundtrip() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.get_setting("k").unwrap(), None);
        store.set_setting("k", "v1").unwrap();
        store.set_setting("k", "v2").unwrap();
        assert_eq!(store.get_setting("k").unwrap().as_deref(), Some("v2"));
    }

    #[test]
    fn chat_sessions_and_messages_crud() {
        let store = Store::open_in_memory().unwrap();
        let p = store.upsert_project("/tmp/p", "p").unwrap();
        let s = store.create_session(p.id, "claude", "hello").unwrap();
        let list = store.list_sessions(p.id).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].1, 0);
        let m1 = store.insert_message(&s.id, "user", "hi", "done").unwrap();
        let m2 = store
            .insert_message(&s.id, "assistant", "", "pending")
            .unwrap();
        store
            .update_message(m2, "hello back", "done", None)
            .unwrap();
        let msgs = store.list_messages(&s.id).unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].id, m1);
        assert_eq!(msgs[1].content, "hello back");
        store.set_cli_session_id(&s.id, "cli-1").unwrap();
        assert_eq!(
            store
                .get_session(&s.id)
                .unwrap()
                .unwrap()
                .cli_session_id
                .as_deref(),
            Some("cli-1")
        );
        store.delete_session(&s.id).unwrap();
        assert!(store.list_messages(&s.id).unwrap().is_empty());
        assert_eq!(
            store.delete_session(&s.id).unwrap_err().code,
            ErrorCode::SessionNotFound
        );
    }
}

// ---------- 流水线运行相关表 ----------

/// `runs` 表行：一次流水线运行。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRow {
    /// 运行 ID，字符串主键，形如 `r-<YYYYMMDD>-<短随机串>`。
    pub id: String,
    /// 所属项目，对应 `projects.id`。
    pub project_id: i64,
    /// 原始需求文本。
    pub requirement: String,
    /// 运行标题；创建时未给出则取需求前 24 个字符。
    pub title: String,
    /// 流水线定义 id（如 `specpilot`）。
    pub pipeline_id: String,
    /// 执行的 agent 标识。
    pub agent_id: String,
    /// 模型名；未指定为 `None`。
    pub model: Option<String>,
    /// Agent 权限模式（如 `workspace_auto`）。
    pub permission: String,
    /// 运行状态，取值为 `RunStatus` 的 snake_case 名（如 `queued` / `running` / `delivered`）。
    pub status: String,
    /// 运行状态快照：流水线 `RunState` 序列化后的 JSON，其 `status` 与 `status` 列同步。
    pub state_json: String,
    /// 创建时间，Unix 毫秒。
    pub created_at: i64,
    /// 最近更新时间，Unix 毫秒（`update_run` 每次刷新）。
    pub updated_at: i64,
}

/// `gate_results` 表行：某次运行某阶段的一次门禁评估结果。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateResultRow {
    /// 自增主键。
    pub id: i64,
    /// 所属运行，对应 `runs.id`。
    pub run_id: String,
    /// 阶段 id。
    pub stage_id: String,
    /// 第几次进入该阶段（从 1 起，含修复重入）。
    pub attempt: i64,
    /// 门禁 preset 名（如 `gate1` / `gate_final`），取自阶段定义的 `gate` 字段。
    pub gate_kind: String,
    /// 是否通过；表中存 INTEGER（0 / 1），读出时转换为布尔。
    pub passed: bool,
    /// 问题列表 JSON（`Problem` 数组）。
    pub problems_json: String,
    /// 门禁被跳过时的原因码；实际执行了评估则为 `None`。
    pub skipped_code: Option<String>,
    /// 写入时间，Unix 毫秒。
    pub created_at: i64,
    /// 门禁执行耗时，毫秒。
    pub duration_ms: Option<i64>,
}

/// `command_runs` 表行：某次运行某阶段的一条命令执行记录。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandRunRow {
    /// 自增主键。
    pub id: i64,
    /// 所属运行，对应 `runs.id`。
    pub run_id: String,
    /// 阶段 id。
    pub stage_id: String,
    /// 实际执行的命令行（模板渲染后）；命令未配置时为空串。
    pub command: String,
    /// 执行时的工作目录（项目根）。
    pub cwd: String,
    /// 开始时间，Unix 毫秒。
    pub started_at: i64,
    /// 结束时间，Unix 毫秒；尚未结束为 `None`。
    pub finished_at: Option<i64>,
    /// 进程退出码；执行失败（无法启动 / 超时）或命令未配置为 `None`。
    pub exit_code: Option<i64>,
    /// 执行耗时，毫秒。
    pub duration_ms: Option<i64>,
    /// 跳过原因码（如命令未配置的 `COMMAND_NOT_CONFIGURED`）；正常执行为 `None`。
    pub skipped_code: Option<String>,
    /// 合并的 stdout / stderr 输出；进程启动失败时为错误信息，命令未配置时为空串。
    pub output: String,
}

impl Store {
    /// 插入一条运行记录（`id` 与两个时间列由调用方给定）。
    ///
    /// @author chiangyang
    pub fn insert_run(&self, row: &RunRow) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO runs(id, project_id, requirement, title, pipeline_id, agent_id, model, permission, status, state_json, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    row.id, row.project_id, row.requirement, row.title, row.pipeline_id,
                    row.agent_id, row.model, row.permission, row.status, row.state_json,
                    row.created_at, row.updated_at
                ],
            )
            .map_err(db_err)?;
        Ok(())
    }

    /// 更新运行的状态列与状态快照，并把 `updated_at` 刷新为当前时间；运行不存在时静默无效果。
    ///
    /// @author chiangyang
    pub fn update_run(&self, id: &str, status: &str, state_json: &str) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE runs SET status = ?1, state_json = ?2, updated_at = ?3 WHERE id = ?4",
                params![status, state_json, now_ms(), id],
            )
            .map_err(db_err)?;
        Ok(())
    }

    /// 按位置下标把查询行映射为 `RunRow`；列顺序须与各条 `SELECT` 的列表一致。
    ///
    /// @author chiangyang
    fn run_row_from(r: &rusqlite::Row) -> rusqlite::Result<RunRow> {
        Ok(RunRow {
            id: r.get(0)?,
            project_id: r.get(1)?,
            requirement: r.get(2)?,
            title: r.get(3)?,
            pipeline_id: r.get(4)?,
            agent_id: r.get(5)?,
            model: r.get(6)?,
            permission: r.get(7)?,
            status: r.get(8)?,
            state_json: r.get(9)?,
            created_at: r.get(10)?,
            updated_at: r.get(11)?,
        })
    }

    /// 按运行 ID 取运行；不存在返回 `None`。
    ///
    /// @author chiangyang
    pub fn get_run(&self, id: &str) -> AppResult<Option<RunRow>> {
        self.conn
            .query_row(
                "SELECT id, project_id, requirement, title, pipeline_id, agent_id, model, permission, status, state_json, created_at, updated_at FROM runs WHERE id = ?1",
                params![id],
                Store::run_row_from,
            )
            .optional()
            .map_err(db_err)
    }

    /// 列出项目的全部运行，按创建时间倒序。
    ///
    /// @author chiangyang
    pub fn list_runs(&self, project_id: i64) -> AppResult<Vec<RunRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, project_id, requirement, title, pipeline_id, agent_id, model, permission, status, state_json, created_at, updated_at FROM runs WHERE project_id = ?1 ORDER BY created_at DESC",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![project_id], Store::run_row_from)
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// 写入一条门禁结果（`created_at` 取当前时间），返回自增 ID。
    ///
    /// @author chiangyang
    #[allow(clippy::too_many_arguments)]
    pub fn insert_gate_result(
        &self,
        run_id: &str,
        stage_id: &str,
        attempt: i64,
        gate_kind: &str,
        passed: bool,
        problems_json: &str,
        skipped_code: Option<&str>,
        duration_ms: Option<i64>,
    ) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO gate_results(run_id, stage_id, attempt, gate_kind, passed, problems_json, skipped_code, created_at, duration_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![run_id, stage_id, attempt, gate_kind, passed, problems_json, skipped_code, now_ms(), duration_ms],
            )
            .map_err(db_err)?;
        Ok(self.conn.last_insert_rowid())
    }

    /// 按写入顺序（ID 升序）列出运行的全部门禁结果。
    ///
    /// @author chiangyang
    pub fn list_gate_results(&self, run_id: &str) -> AppResult<Vec<GateResultRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, run_id, stage_id, attempt, gate_kind, passed, problems_json, skipped_code, created_at, duration_ms
                 FROM gate_results WHERE run_id = ?1 ORDER BY id ASC",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![run_id], |r| {
                Ok(GateResultRow {
                    id: r.get(0)?,
                    run_id: r.get(1)?,
                    stage_id: r.get(2)?,
                    attempt: r.get(3)?,
                    gate_kind: r.get(4)?,
                    // SQLite 无布尔类型：passed 列存 INTEGER，非 0 即为通过
                    passed: r.get::<_, i64>(5)? != 0,
                    problems_json: r.get(6)?,
                    skipped_code: r.get(7)?,
                    created_at: r.get(8)?,
                    duration_ms: r.get(9)?,
                })
            })
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    /// 登记一条命令执行：写入命令行与工作目录，`started_at` 取当前时间；返回自增 ID。
    /// 结束信息（退出码、耗时、输出等）由 `finish_command_run` 回填。
    ///
    /// @author chiangyang
    pub fn insert_command_run(
        &self,
        run_id: &str,
        stage_id: &str,
        command: &str,
        cwd: &str,
    ) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO command_runs(run_id, stage_id, command, cwd, started_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![run_id, stage_id, command, cwd, now_ms()],
            )
            .map_err(db_err)?;
        Ok(self.conn.last_insert_rowid())
    }

    /// 回填命令执行的结束信息：`finished_at` 取当前时间，连同退出码、耗时、跳过原因码与输出
    /// 一并写入；记录不存在时静默无效果。
    ///
    /// @author chiangyang
    pub fn finish_command_run(
        &self,
        id: i64,
        exit_code: Option<i64>,
        duration_ms: i64,
        skipped_code: Option<&str>,
        output: &str,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE command_runs SET finished_at = ?1, exit_code = ?2, duration_ms = ?3, skipped_code = ?4, output = ?5 WHERE id = ?6",
                params![now_ms(), exit_code, duration_ms, skipped_code, output, id],
            )
            .map_err(db_err)?;
        Ok(())
    }

    /// 按写入顺序（ID 升序）列出运行的全部命令执行记录。
    ///
    /// @author chiangyang
    pub fn list_command_runs(&self, run_id: &str) -> AppResult<Vec<CommandRunRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, run_id, stage_id, command, cwd, started_at, finished_at, exit_code, duration_ms, skipped_code, output
                 FROM command_runs WHERE run_id = ?1 ORDER BY id ASC",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![run_id], |r| {
                Ok(CommandRunRow {
                    id: r.get(0)?,
                    run_id: r.get(1)?,
                    stage_id: r.get(2)?,
                    command: r.get(3)?,
                    cwd: r.get(4)?,
                    started_at: r.get(5)?,
                    finished_at: r.get(6)?,
                    exit_code: r.get(7)?,
                    duration_ms: r.get(8)?,
                    skipped_code: r.get(9)?,
                    output: r.get(10)?,
                })
            })
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod run_store_tests {
    use super::*;

    #[test]
    fn runs_gate_and_command_rows_roundtrip() {
        let store = Store::open_in_memory().unwrap();
        let row = RunRow {
            id: "r-1".into(),
            project_id: 1,
            requirement: "做一个待办".into(),
            title: "待办".into(),
            pipeline_id: "specpilot".into(),
            agent_id: "claude".into(),
            model: None,
            permission: "workspace_auto".into(),
            status: "queued".into(),
            state_json: "{}".into(),
            created_at: 1,
            updated_at: 1,
        };
        store.insert_run(&row).unwrap();
        store.update_run("r-1", "running", "{\"x\":1}").unwrap();
        let got = store.get_run("r-1").unwrap().unwrap();
        assert_eq!(got.status, "running");
        assert_eq!(store.list_runs(1).unwrap().len(), 1);
        assert!(store.list_runs(2).unwrap().is_empty());

        store
            .insert_gate_result(
                "r-1",
                "requirements",
                1,
                "gate1",
                false,
                "[{\"code\":\"X\"}]",
                None,
                Some(5),
            )
            .unwrap();
        let gates = store.list_gate_results("r-1").unwrap();
        assert_eq!(gates.len(), 1);
        assert!(!gates[0].passed);

        let cid = store
            .insert_command_run("r-1", "build", "cargo build", "/p")
            .unwrap();
        store
            .finish_command_run(cid, Some(0), 12, None, "ok")
            .unwrap();
        let cmds = store.list_command_runs("r-1").unwrap();
        assert_eq!(cmds.len(), 1);
        assert_eq!(cmds[0].exit_code, Some(0));
        assert_eq!(cmds[0].output, "ok");
    }
}

/// `run_events` 表行：运行过程中追加的一条事件（用于恢复与回放）。
/// 表中的 `run_id` 列不映射到行结构，查询已按其过滤。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunEventRow {
    /// 自增主键。
    pub id: i64,
    /// 事件时间，Unix 毫秒。
    pub ts: i64,
    /// 事件种类（如 `transition` / `checkpoint` / `stage_inputs`）。
    pub kind: String,
    /// 事件载荷 JSON。
    pub payload_json: String,
}

impl Store {
    /// 追加一条运行事件：`ts` 取当前时间，载荷序列化为 JSON 字符串。
    ///
    /// @author chiangyang
    pub fn insert_run_event(
        &self,
        run_id: &str,
        kind: &str,
        payload: &serde_json::Value,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO run_events(run_id, ts, kind, payload_json) VALUES (?1, ?2, ?3, ?4)",
                params![run_id, now_ms(), kind, payload.to_string()],
            )
            .map_err(db_err)?;
        Ok(())
    }

    pub fn list_run_events(&self, run_id: &str) -> AppResult<Vec<RunEventRow>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, ts, kind, payload_json FROM run_events WHERE run_id = ?1 ORDER BY id ASC")
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![run_id], |r| {
                Ok(RunEventRow {
                    id: r.get(0)?,
                    ts: r.get(1)?,
                    kind: r.get(2)?,
                    payload_json: r.get(3)?,
                })
            })
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }
}

impl Store {
    /// 启动恢复：把上次会话遗留的 queued/running 运行标为 interrupted（状态列与 state_json 同步）。
    pub fn recover_interrupted_runs(&self) -> AppResult<usize> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, state_json FROM runs WHERE status IN ('queued', 'running')")
            .map_err(db_err)?;
        let rows: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(db_err)?
            .filter_map(|r| r.ok())
            .collect();
        let mut count = 0;
        for (id, state_json) in rows {
            let updated = match serde_json::from_str::<serde_json::Value>(&state_json) {
                Ok(mut v) => {
                    v["status"] = serde_json::json!("interrupted");
                    v.to_string()
                }
                Err(_) => state_json,
            };
            self.conn
                .execute(
                    "UPDATE runs SET status = 'interrupted', state_json = ?1, updated_at = ?2 WHERE id = ?3",
                    params![updated, now_ms(), id],
                )
                .map_err(db_err)?;
            count += 1;
        }
        Ok(count)
    }
}

#[cfg(test)]
mod recover_tests {
    use super::*;

    fn sample_run(id: &str, status: &str, state_status: &str) -> RunRow {
        RunRow {
            id: id.into(),
            project_id: 1,
            requirement: "r".into(),
            title: "t".into(),
            pipeline_id: "specpilot".into(),
            agent_id: "claude".into(),
            model: None,
            permission: "workspace_auto".into(),
            status: status.into(),
            state_json: format!("{{\"id\":\"{id}\",\"status\":\"{state_status}\"}}"),
            created_at: 1,
            updated_at: 1,
        }
    }

    #[test]
    fn recover_marks_only_active_runs_interrupted() {
        let store = Store::open_in_memory().unwrap();
        store
            .insert_run(&sample_run("r-queued", "queued", "queued"))
            .unwrap();
        store
            .insert_run(&sample_run("r-running", "running", "running"))
            .unwrap();
        store
            .insert_run(&sample_run(
                "r-waiting",
                "waiting_checkpoint",
                "waiting_checkpoint",
            ))
            .unwrap();
        store
            .insert_run(&sample_run("r-done", "delivered", "delivered"))
            .unwrap();

        let n = store.recover_interrupted_runs().unwrap();
        assert_eq!(n, 2);
        assert_eq!(
            store.get_run("r-queued").unwrap().unwrap().status,
            "interrupted"
        );
        let running = store.get_run("r-running").unwrap().unwrap();
        assert_eq!(running.status, "interrupted");
        assert!(running.state_json.contains("\"interrupted\""));
        assert_eq!(
            store.get_run("r-waiting").unwrap().unwrap().status,
            "waiting_checkpoint"
        );
        assert_eq!(
            store.get_run("r-done").unwrap().unwrap().status,
            "delivered"
        );
        // 幂等
        assert_eq!(store.recover_interrupted_runs().unwrap(), 0);
    }
}

impl Store {
    /// 消息级恢复：上次退出时遗留的 pending/streaming 消息标记为 error(INTERRUPTED)。
    pub fn recover_messages(&self) -> AppResult<usize> {
        let changed = self
            .conn
            .execute(
                "UPDATE chat_messages SET status = 'error', error_code = 'INTERRUPTED' WHERE status IN ('pending', 'streaming')",
                [],
            )
            .map_err(db_err)?;
        Ok(changed)
    }
}

#[cfg(test)]
mod durability_tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn corrupt_db_backed_up_and_reopened() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("specpilot.db");
        std::fs::write(&path, b"this is not a sqlite database at all").unwrap();
        let store = Store::open(&path).unwrap();
        let p = store.upsert_project("/tmp/x", "x").unwrap();
        assert!(p.id > 0);
        let backups: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".bak-"))
            .collect();
        assert!(!backups.is_empty(), "corrupt db must be renamed to .bak-*");
    }

    #[test]
    fn recover_messages_marks_streaming_as_interrupted() {
        let store = Store::open_in_memory().unwrap();
        let p = store.upsert_project("/tmp/p", "p").unwrap();
        let s = store.create_session(p.id, "claude", "t").unwrap();
        let m1 = store
            .insert_message(&s.id, "assistant", "", "streaming")
            .unwrap();
        let m2 = store
            .insert_message(&s.id, "assistant", "", "done")
            .unwrap();
        let n = store.recover_messages().unwrap();
        assert_eq!(n, 1);
        let msgs = store.list_messages(&s.id).unwrap();
        let a = msgs.iter().find(|m| m.id == m1).unwrap();
        assert_eq!(a.status, "error");
        assert_eq!(a.error_code.as_deref(), Some("INTERRUPTED"));
        let b = msgs.iter().find(|m| m.id == m2).unwrap();
        assert_eq!(b.status, "done");
    }

    #[test]
    fn concurrent_run_event_writers_do_not_busy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("specpilot.db");
        let store = Arc::new(Mutex::new(Store::open(&path).unwrap()));
        let mut handles = Vec::new();
        for t in 0..3 {
            let s = store.clone();
            handles.push(std::thread::spawn(move || {
                for i in 0..300 {
                    let guard = s.lock().unwrap();
                    guard
                        .insert_run_event("r-1", "test", &serde_json::json!({"t": t, "i": i}))
                        .unwrap();
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let n = store.lock().unwrap().list_run_events("r-1").unwrap().len();
        assert_eq!(n, 900);
    }
}

impl Store {
    pub fn get_command_run(&self, id: i64) -> AppResult<Option<CommandRunRow>> {
        self.conn
            .query_row(
                "SELECT id, run_id, stage_id, command, cwd, started_at, finished_at, exit_code, duration_ms, skipped_code, output
                 FROM command_runs WHERE id = ?1",
                params![id],
                |r| {
                    Ok(CommandRunRow {
                        id: r.get(0)?,
                        run_id: r.get(1)?,
                        stage_id: r.get(2)?,
                        command: r.get(3)?,
                        cwd: r.get(4)?,
                        started_at: r.get(5)?,
                        finished_at: r.get(6)?,
                        exit_code: r.get(7)?,
                        duration_ms: r.get(8)?,
                        skipped_code: r.get(9)?,
                        output: r.get(10)?,
                    })
                },
            )
            .optional()
            .map_err(db_err)
    }
}
