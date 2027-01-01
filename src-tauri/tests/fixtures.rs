//! T9 真实 CLI 事件夹具校验：
//! - `jsonl_valid`：所有 JSONL 夹具每行可解析为 JSON，且覆盖 manifest 声明的行特征；
//! - `manifest`：manifest 与 02-design §4.3.3 / §4.3.4 映射一致、目录内无未登记夹具，
//!   `not-logged-in` 文本夹具命中鉴权错误模式；
//! - `parse_all_fixtures`：真实录制的夹具交给解析器不 panic 且得到预期 AgentEvent 集合。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use specpilot_lib::agent::claude::{parse_line as claude_parse, ClaudeParseState};
use specpilot_lib::agent::codex::{parse_line as codex_parse, CodexParseState};
use specpilot_lib::agent::event::AgentEvent;
use specpilot_lib::agent::login::is_auth_error;

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

fn load_manifest() -> Value {
    let path = fixtures_dir().join("manifest.json");
    let text = std::fs::read_to_string(&path).expect("read manifest.json");
    serde_json::from_str(&text).expect("parse manifest.json")
}

fn fixtures(manifest: &Value) -> &Vec<Value> {
    manifest
        .get("fixtures")
        .and_then(Value::as_array)
        .expect("manifest.fixtures")
}

/// 行特征匹配：`type` 或 `type/sub`（sub 可为 subtype、item.type、event.type）。
fn line_matches(v: &Value, pattern: &str) -> bool {
    let Some((top, sub)) = pattern.split_once('/') else {
        return v.get("type").and_then(Value::as_str) == Some(pattern);
    };
    if v.get("type").and_then(Value::as_str) != Some(top) {
        return false;
    }
    [
        v.get("subtype"),
        v.pointer("/item/type"),
        v.pointer("/event/type"),
    ]
    .iter()
    .any(|x| x.and_then(Value::as_str) == Some(sub))
}

fn jsonl_files(dir: &Path, out: &mut Vec<String>, prefix: &str) {
    for entry in std::fs::read_dir(dir).expect("read fixtures dir") {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let rel = format!("{prefix}{name}");
        if path.is_dir() {
            jsonl_files(&path, out, &format!("{rel}/"));
        } else if name.ends_with(".jsonl") {
            out.push(rel);
        }
    }
}

#[test]
fn jsonl_valid() {
    let manifest = load_manifest();
    let mut checked = 0;
    for fx in fixtures(&manifest) {
        if fx.get("format").and_then(Value::as_str) != Some("jsonl") {
            continue;
        }
        let file = fx["file"].as_str().expect("fixture.file");
        let path = fixtures_dir().join(file);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {file}: {e}"));
        let mut lines = 0;
        let mut parsed = Vec::new();
        for (idx, raw) in text.lines().enumerate() {
            let raw = raw.trim();
            if raw.is_empty() {
                continue;
            }
            let v: Value = serde_json::from_str(raw)
                .unwrap_or_else(|e| panic!("{file}:{} invalid JSON: {e}", idx + 1));
            parsed.push(v);
            lines += 1;
        }
        assert!(lines > 0, "{file} should not be empty");
        for pattern in fx["expectTypes"].as_array().expect("expectTypes") {
            let p = pattern.as_str().expect("string pattern");
            assert!(
                parsed.iter().any(|v| line_matches(v, p)),
                "{file} 缺少行特征 {p}"
            );
        }
        checked += 1;
    }
    assert!(
        checked >= 8,
        "expected at least 8 JSONL fixtures, checked {checked}"
    );
}

#[test]
fn manifest() {
    let manifest = load_manifest();
    let mapping = &manifest["mapping"];
    assert_eq!(
        mapping.get("claude").and_then(Value::as_str),
        Some("docs/02-design.md §4.3.3")
    );
    assert_eq!(
        mapping.get("codex").and_then(Value::as_str),
        Some("docs/02-design.md §4.3.4")
    );

    let mut listed = BTreeSet::new();
    for fx in fixtures(&manifest) {
        let agent = fx["agent"].as_str().expect("agent");
        let file = fx["file"].as_str().expect("file");
        let scenario = fx["scenario"].as_str().expect("scenario");
        let section = fx["designSection"].as_str().expect("designSection");
        assert!(!scenario.is_empty());
        assert!(
            file.starts_with(&format!("{agent}/")),
            "{file} 应以 {agent}/ 开头"
        );
        let expected_section = match agent {
            "claude" => "4.3.3",
            "codex" => "4.3.4",
            other => panic!("unknown agent {other}"),
        };
        assert_eq!(section, expected_section, "{file} 设计表映射错误");
        assert!(fixtures_dir().join(file).is_file(), "{file} 文件缺失");
        assert!(
            fx["expectEvents"]
                .as_array()
                .map(|a| !a.is_empty())
                .unwrap_or(false)
                || fx.get("expectAuthError").and_then(Value::as_bool) == Some(true),
            "{file} 缺少期望事件或鉴权断言"
        );
        if let Some(format) = fx.get("format").and_then(Value::as_str) {
            if format == "jsonl" {
                listed.insert(file.to_string());
            }
        }
        if fx.get("expectAuthError").and_then(Value::as_bool) == Some(true) {
            let text =
                std::fs::read_to_string(fixtures_dir().join(file)).expect("read text fixture");
            assert!(is_auth_error(&text), "{file} 应命中鉴权错误模式");
        }
    }

    let mut on_disk = Vec::new();
    jsonl_files(&fixtures_dir(), &mut on_disk, "");
    let on_disk: BTreeSet<String> = on_disk.into_iter().collect();
    assert_eq!(
        listed, on_disk,
        "manifest 与 tests/fixtures 下 JSONL 文件不一致"
    );
}

fn event_name(ev: &AgentEvent) -> &'static str {
    match ev {
        AgentEvent::SessionStarted { .. } => "SessionStarted",
        AgentEvent::TextDelta { .. } => "TextDelta",
        AgentEvent::ToolCallStart { .. } => "ToolCallStart",
        AgentEvent::ToolCallEnd { .. } => "ToolCallEnd",
        AgentEvent::FileChange { .. } => "FileChange",
        AgentEvent::Completed { .. } => "Completed",
        AgentEvent::Error { .. } => "Error",
        AgentEvent::Stopped { .. } => "Stopped",
        AgentEvent::Unknown { .. } => "Unknown",
    }
}

#[test]
fn parse_all_fixtures() {
    let manifest = load_manifest();
    for fx in fixtures(&manifest) {
        if fx.get("format").and_then(Value::as_str) != Some("jsonl") {
            continue;
        }
        let agent = fx["agent"].as_str().expect("agent");
        let file = fx["file"].as_str().expect("file");
        let text = std::fs::read_to_string(fixtures_dir().join(file)).expect("read fixture");
        let mut seen: BTreeSet<&'static str> = BTreeSet::new();
        match agent {
            "claude" => {
                let mut state = ClaudeParseState::new();
                for line in text.lines().filter(|l| !l.trim().is_empty()) {
                    for ev in claude_parse(line, &mut state) {
                        seen.insert(event_name(&ev));
                    }
                }
            }
            "codex" => {
                let mut state = CodexParseState::new();
                for line in text.lines().filter(|l| !l.trim().is_empty()) {
                    for ev in codex_parse(line, &mut state) {
                        seen.insert(event_name(&ev));
                    }
                }
            }
            other => panic!("unknown agent {other}"),
        }
        for expected in fx["expectEvents"].as_array().expect("expectEvents") {
            let e = expected.as_str().expect("event name");
            assert!(
                seen.contains(e),
                "{file} 解析事件缺少 {e}（实际: {seen:?}）"
            );
        }
    }
}
