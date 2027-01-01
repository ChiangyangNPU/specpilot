//! 项目命令探测：按生态常见清单文件推断 build / lint / test（均可空）。

use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedCommands {
    pub build: Option<String>,
    pub lint: Option<String>,
    pub test: Option<String>,
}

fn read(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// 从项目根探测构建 / Lint / 测试命令。探测不到返回全空（合法，SRS 假设 7.2-8）。
pub fn detect(root: &Path) -> DetectedCommands {
    let mut out = DetectedCommands::default();

    // package.json
    if let Some(text) = read(&root.join("package.json")) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(scripts) = v.get("scripts").and_then(|s| s.as_object()) {
                let has = |k: &str| scripts.contains_key(k);
                if has("build") {
                    out.build = Some("npm run build".into());
                }
                if has("lint") {
                    out.lint = Some("npm run lint".into());
                }
                if has("test") {
                    out.test = Some("npm test".into());
                }
            }
        }
    }

    // Cargo.toml
    if root.join("Cargo.toml").is_file() && out.build.is_none() && out.test.is_none() {
        out.build = Some("cargo build".into());
        out.test = Some("cargo test".into());
        out.lint = Some("cargo clippy -- -D warnings".into());
    }

    // pyproject.toml
    if root.join("pyproject.toml").is_file() && out.test.is_none() {
        out.test = Some("python3 -m pytest".into());
    }

    // go.mod
    if root.join("go.mod").is_file() && out.build.is_none() {
        out.build = Some("go build ./...".into());
        out.test = Some("go test ./...".into());
    }

    // Makefile
    if let Some(text) = read(&root.join("Makefile")) {
        if (text.contains("\ntest:") || text.starts_with("test:")) && out.test.is_none() {
            out.test = Some("make test".into());
        }
        if (text.contains("\nbuild:") || text.starts_with("build:")) && out.build.is_none() {
            out.build = Some("make build".into());
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_project_yields_all_none() {
        let dir = tempfile::tempdir().unwrap();
        let d = detect(dir.path());
        assert_eq!(d, DetectedCommands::default());
    }

    #[test]
    fn detects_node_rust_python_go_make() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"scripts":{"build":"vite build","lint":"eslint .","test":"vitest"}}"#,
        )
        .unwrap();
        let d = detect(dir.path());
        assert_eq!(d.build.as_deref(), Some("npm run build"));
        assert_eq!(d.lint.as_deref(), Some("npm run lint"));
        assert_eq!(d.test.as_deref(), Some("npm test"));

        let rust = tempfile::tempdir().unwrap();
        std::fs::write(rust.path().join("Cargo.toml"), "[package]\nname=\"x\"").unwrap();
        let d = detect(rust.path());
        assert_eq!(d.test.as_deref(), Some("cargo test"));

        let py = tempfile::tempdir().unwrap();
        std::fs::write(py.path().join("pyproject.toml"), "[project]").unwrap();
        assert_eq!(detect(py.path()).test.as_deref(), Some("python3 -m pytest"));

        let go = tempfile::tempdir().unwrap();
        std::fs::write(go.path().join("go.mod"), "module x").unwrap();
        assert_eq!(detect(go.path()).build.as_deref(), Some("go build ./..."));

        let mk = tempfile::tempdir().unwrap();
        std::fs::write(mk.path().join("Makefile"), "test:\n\techo ok\n").unwrap();
        assert_eq!(detect(mk.path()).test.as_deref(), Some("make test"));
    }
}
