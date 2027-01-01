//! 统一错误模型：`AppError { code, message, details }`。
//! `code` 序列化为 SCREAMING_SNAKE 字符串，前端按码查 i18n 文案（后端不含 UI 文案）。

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    // Agent
    AgentNotFound,
    AgentNotLoggedIn,
    AgentFailed,
    AgentBusy,
    // 资源
    ProjectNotFound,
    SessionNotFound,
    RunNotFound,
    PipelineNotFound,
    LogNotFound,
    // 运行状态
    RunStateInvalid,
    // Skill
    SkillNotReady,
    SkillPullFailed,
    SkillInvalidDir,
    SkillFilesMissing,
    SkillMirrorUnreachable,
    // 流水线定义
    PipelineInvalid,
    PipelineReadOnly,
    ValidationFailed,
    DuplicateStageId,
    InvalidId,
    DanglingStageRef,
    InvalidOnFailTarget,
    UnreachableStage,
    InvalidSessionRef,
    UnknownVar,
    VarsMissing,
    NoAgentStage,
    MissingField,
    // 文件
    PathOutsideProject,
    PathOutsideSkill,
    FileTooLarge,
    FileBinary,
    FileModifiedOnDisk,
    FileFrozen,
    IoError,
    // Git
    GitNotRepo,
    GitConflict,
    GitNotFf,
    GitNothingToCommit,
    GitNothingToMerge,
    GitFailed,
    WorktreeFailed,
    // 终端
    PtySpawnFailed,
    // 生命周期
    Timeout,
    Cancelled,
    Interrupted,
    // 存储
    DbCorrupted,
    InternalError,
}

#[derive(Debug, Clone, Serialize, Deserialize, Error)]
#[error("{message}")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
}

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: None,
        }
    }

    pub fn with_details(mut self, details: serde_json::Value) -> Self {
        self.details = Some(details);
        self
    }
}

pub type AppResult<T> = Result<T, AppError>;

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        AppError::new(ErrorCode::IoError, err.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_serializes_screaming_snake() {
        let v = serde_json::to_value(ErrorCode::PathOutsideProject).unwrap();
        assert_eq!(v, serde_json::json!("PATH_OUTSIDE_PROJECT"));
        let v = serde_json::to_value(ErrorCode::AgentNotLoggedIn).unwrap();
        assert_eq!(v, serde_json::json!("AGENT_NOT_LOGGED_IN"));
        let v = serde_json::to_value(ErrorCode::DbCorrupted).unwrap();
        assert_eq!(v, serde_json::json!("DB_CORRUPTED"));
    }

    #[test]
    fn error_omits_details_when_none() {
        let e = AppError::new(ErrorCode::IoError, "boom");
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["code"], "IO_ERROR");
        assert_eq!(v["message"], "boom");
        assert!(v.get("details").is_none());
        assert_eq!(e.to_string(), "boom");
    }

    #[test]
    fn error_with_details_roundtrips() {
        let e = AppError::new(ErrorCode::ValidationFailed, "bad")
            .with_details(serde_json::json!({"field": "maxParallel"}));
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["details"]["field"], "maxParallel");
        let back: AppError = serde_json::from_value(v).unwrap();
        assert_eq!(back.code, ErrorCode::ValidationFailed);
    }
}
