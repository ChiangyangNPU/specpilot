//! 平台默认 shell。
//!
//! @author chiangyang

/// 默认 shell 的启动规格：可执行程序与参数。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellSpec {
    pub program: String,
    pub args: Vec<String>,
}

/// macOS/Linux 取 `$SHELL`（缺省 `/bin/zsh`）；Windows 取 PowerShell（pwsh 优先，否则 powershell.exe）。
///
/// @author chiangyang
pub fn default_shell() -> ShellSpec {
    #[cfg(not(windows))]
    {
        let program = std::env::var("SHELL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "/bin/zsh".to_string());
        ShellSpec {
            program,
            args: vec!["-l".to_string()],
        }
    }
    #[cfg(windows)]
    {
        let program = if which::which("pwsh").is_ok() {
            "pwsh".to_string()
        } else {
            "powershell.exe".to_string()
        };
        ShellSpec {
            program,
            args: vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shell_is_non_empty() {
        let spec = default_shell();
        assert!(!spec.program.is_empty());
        #[cfg(not(windows))]
        {
            assert_eq!(spec.args, vec!["-l".to_string()]);
            if let Ok(shell) = std::env::var("SHELL") {
                if !shell.trim().is_empty() {
                    assert_eq!(spec.program, shell);
                }
            }
        }
    }
}
