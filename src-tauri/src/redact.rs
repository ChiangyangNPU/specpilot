//! 脱敏层：所有落盘 sink（日志、事件入库、工具输出、命令输出）共用。
//! 原则：宁可多遮，不可漏出凭证原值。
//!
//! @author chiangyang

use std::sync::OnceLock;

use regex::Regex;

/// 脱敏正则集合（一次性编译，经 `patterns` 惰性初始化后全局复用）。
///
/// @author chiangyang
struct Patterns {
    /// Anthropic 密钥：`sk-ant-` 前缀 + 至少 8 位字母数字 / `_` / `-`。
    anthropic: Regex,
    /// GitHub 令牌：`ghp_` / `gho_` / `ghu_` / `ghs_` / `ghr_` 前缀 + 至少 8 位字母数字。
    github: Regex,
    /// HTTP `Bearer <token>`（大小写不敏感；token 由字母数字与 `.` `_` `-` 组成）。
    bearer: Regex,
    /// 键值对：键名含 `API_KEY` / `APIKEY` / `TOKEN` / `SECRET` / `PASSWORD` / `PASSWD` 之一（大小写不敏感），
    /// 后接 `=` 或 `:`，值到首个空白或引号为止。
    kv: Regex,
    /// URL 里的 userinfo：`scheme://user:pass@` 中的用户信息段。
    userinfo: Regex,
}

/// 取全局唯一的脱敏正则集合；首次调用时编译。
///
/// @author chiangyang
fn patterns() -> &'static Patterns {
    // 放在函数内静态量里：正则只在首次调用时编译一次，之后零成本复用
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        anthropic: Regex::new(r"sk-ant-[A-Za-z0-9_\-]{8,}").unwrap(),
        github: Regex::new(r"gh[pousr]_[A-Za-z0-9]{8,}").unwrap(),
        bearer: Regex::new(r"(?i)\bBearer\s+[A-Za-z0-9._\-]+").unwrap(),
        kv: Regex::new(
            r#"(?i)((?:API_KEY|APIKEY|TOKEN|SECRET|PASSWORD|PASSWD)\s*[=:]\s*)[^\s'\"]+"#,
        )
        .unwrap(),
        userinfo: Regex::new(r"([A-Za-z][A-Za-z0-9+.\-]*://)([^/@\s]+)@").unwrap(),
    })
}

/// 对任意文本做脱敏，返回替换后的新字符串。
///
/// @author chiangyang
pub fn redact(input: &str) -> String {
    let p = patterns();
    // 替换串里的 `${1}` 回引捕获组：键名 / scheme 前缀原样保留，只把值换成 ***
    let s = p.anthropic.replace_all(input, "sk-ant-***");
    let s = p.github.replace_all(&s, "ghp_***");
    let s = p.bearer.replace_all(&s, "Bearer ***");
    let s = p.kv.replace_all(&s, "${1}***");
    let s = p.userinfo.replace_all(&s, "${1}***@");
    s.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_anthropic_and_github_tokens() {
        let out = redact("key=sk-ant-api03-ABCDEFGH12345678 and ghp_ABCDEFGH12345678");
        assert!(!out.contains("sk-ant-api03-ABCDEFGH12345678"));
        assert!(!out.contains("ghp_ABCDEFGH12345678"));
        assert!(out.contains("sk-ant-***"));
        assert!(out.contains("ghp_***"));
    }

    #[test]
    fn masks_bearer_and_key_values() {
        let out =
            redact("Authorization: Bearer abc.def-123\nAPI_KEY=supersecret\npassword: hunter2");
        assert!(out.contains("Bearer ***"));
        assert!(!out.contains("supersecret"));
        assert!(!out.contains("hunter2"));
        let env = redact("OPENAI_API_KEY=sk-proj-SUPERSECRETVALUE");
        assert_eq!(env, "OPENAI_API_KEY=***");
        assert!(!env.contains("SUPERSECRETVALUE"));
    }

    #[test]
    fn masks_proxy_userinfo() {
        let out = redact("http://alice:topsecret@proxy.example.com:8080");
        assert!(out.contains("http://***@proxy.example.com:8080"));
        assert!(!out.contains("topsecret"));
    }

    #[test]
    fn does_not_touch_non_secret_partial_matches() {
        assert_eq!(redact("sk-ant short"), "sk-ant short");
        assert_eq!(redact("ghp_123"), "ghp_123");
        assert_eq!(redact("plain text"), "plain text");
        let long = "a".repeat(200_000);
        assert_eq!(redact(&long).len(), long.len());
    }
}
