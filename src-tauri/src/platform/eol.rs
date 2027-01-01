//! 换行风格：读取兼容 CRLF，写回保留原文件风格；新文件跟随平台。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Eol {
    Lf,
    Crlf,
    Mixed,
}

impl Eol {
    /// 当前平台的默认换行（Windows 为 CRLF，其他为 LF）。
    pub fn platform_default() -> Eol {
        if cfg!(windows) {
            Eol::Crlf
        } else {
            Eol::Lf
        }
    }
}

pub fn detect_eol(text: &str) -> Eol {
    let crlf = text.matches("\r\n").count();
    let lf_only = text.matches('\n').count() - crlf;
    let cr_only = text.matches('\r').count() - crlf;
    match (crlf > 0, lf_only > 0 || cr_only > 0) {
        (true, true) => Eol::Mixed,
        (true, false) => Eol::Crlf,
        (false, _) => Eol::Lf,
    }
}

/// 归一为 LF（编辑与解析前使用）。
pub fn to_lf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// 按原文件风格写回（Mixed 保持 LF 归一后的内容，由调用方决定）。
pub fn apply_eol(lf_text: &str, eol: Eol) -> String {
    match eol {
        Eol::Crlf => lf_text.replace('\n', "\r\n"),
        Eol::Lf | Eol::Mixed => lf_text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_all_three_styles() {
        assert_eq!(detect_eol("a\nb\n"), Eol::Lf);
        assert_eq!(detect_eol("a\r\nb\r\n"), Eol::Crlf);
        assert_eq!(detect_eol("a\r\nb\n"), Eol::Mixed);
        assert_eq!(detect_eol("single line"), Eol::Lf);
    }

    #[test]
    fn roundtrip_preserves_each_style() {
        for (raw, eol) in [("a\nb\n", Eol::Lf), ("a\r\nb\r\n", Eol::Crlf)] {
            let lf = to_lf(raw);
            assert_eq!(lf, "a\nb\n");
            let back = apply_eol(&lf, eol);
            assert_eq!(back, raw);
            assert_eq!(detect_eol(&back), eol);
        }
        let mixed = "a\r\nb\nc\r\n";
        assert_eq!(detect_eol(mixed), Eol::Mixed);
        assert_eq!(to_lf(mixed), "a\nb\nc\n");
    }

    #[test]
    fn lone_cr_is_treated_as_newline() {
        assert_eq!(to_lf("a\rb"), "a\nb");
        assert_eq!(detect_eol("a\rb"), Eol::Lf);
    }
}
