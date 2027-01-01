//! 脱敏层：所有落盘 sink（日志、事件入库、工具输出、命令输出）共用。
//! 原则：宁可多遮，不可漏出凭证原值。

use std::sync::OnceLock;

use regex::Regex;

struct Patterns {
    anthropic: Regex,
    github: Regex,
    bearer: Regex,
    kv: Regex,
    userinfo: Regex,
}

fn patterns() -> &'static Patterns {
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
pub fn redact(input: &str) -> String {
    let p = patterns();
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
