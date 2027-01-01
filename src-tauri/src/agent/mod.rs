//! Agent 接入层：统一事件模型 + 各 CLI（claude / codex / deepseek）的事件解析、登录判定与参数构造。

pub mod claude;
pub mod codex;
pub mod dsh;
pub mod event;
pub mod login;
pub mod spawn;

pub use event::*;

/// 按 agent 选择事件解析器；各 CLI 的输出差异在各自解析器内消化。
pub enum Parser {
    Claude(claude::ClaudeParseState),
    Codex(codex::CodexParseState),
    Dsh(dsh::DshParseState),
}

impl Parser {
    pub fn new(agent_id: &str) -> Self {
        match agent_id {
            "codex" => Self::Codex(codex::CodexParseState::new()),
            "deepseek" => Self::Dsh(dsh::DshParseState::new()),
            _ => Self::Claude(claude::ClaudeParseState::new()),
        }
    }

    pub fn parse_line(&mut self, line: &str) -> Vec<AgentEvent> {
        match self {
            Self::Claude(s) => claude::parse_line(line, s),
            Self::Codex(s) => codex::parse_line(line, s),
            Self::Dsh(s) => dsh::parse_line(line, s),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_dispatches_by_agent() {
        let mut dsh = Parser::new("deepseek");
        let ev = dsh.parse_line(r#"{"type":"text","text":"hi"}"#);
        assert!(matches!(&ev[0], AgentEvent::TextDelta { text, .. } if text == "hi"));

        let mut codex = Parser::new("codex");
        let ev = codex.parse_line(r#"{"msg":{"type":"agent_message","message":"hi"}}"#);
        assert!(matches!(&ev[0], AgentEvent::TextDelta { .. }));

        let mut claude = Parser::new("claude");
        let ev = claude.parse_line(r#"{"type":"system","subtype":"init","session_id":"s1"}"#);
        assert!(
            matches!(&ev[0], AgentEvent::SessionStarted { session_id, .. } if session_id == "s1")
        );
    }
}
