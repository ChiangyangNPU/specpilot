//! 沙箱能力矩阵：按「平台 × CLI」给出"工作区内自动"档下命令是否真的受沙箱约束。
//! Windows 原生可用性待 VA-15 实机核实，此前一律视为不可用（界面横幅提示"命令不受限"）。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SandboxCapability {
    Available,
    Unavailable,
}

/// `platform_is_windows` 显式传入，便于跨平台单测四格。
pub fn capability(agent_id: &str, platform_is_windows: bool) -> SandboxCapability {
    match (agent_id, platform_is_windows) {
        ("claude", false) => SandboxCapability::Available,
        ("codex", false) => SandboxCapability::Available,
        _ => SandboxCapability::Unavailable,
    }
}

/// 当前平台的沙箱能力。
pub fn capability_current(agent_id: &str) -> SandboxCapability {
    capability(agent_id, cfg!(windows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_four_cells() {
        assert_eq!(capability("claude", false), SandboxCapability::Available);
        assert_eq!(capability("codex", false), SandboxCapability::Available);
        assert_eq!(capability("claude", true), SandboxCapability::Unavailable);
        assert_eq!(capability("codex", true), SandboxCapability::Unavailable);
        assert_eq!(capability("unknown", false), SandboxCapability::Unavailable);
    }

    #[test]
    fn serializes_lowercase() {
        assert_eq!(
            serde_json::to_value(SandboxCapability::Unavailable).unwrap(),
            "unavailable"
        );
        assert_eq!(
            serde_json::to_value(SandboxCapability::Available).unwrap(),
            "available"
        );
    }
}
