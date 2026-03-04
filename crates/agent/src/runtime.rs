use crate::llm::{ChatMessage, LlmClient};
use crate::tools::ToolRegistry;
use anyhow::{Result, bail};
use serde::Deserialize;

const SYSTEM_PROMPT: &str = r#"You are Limen Agent.
Return one of these JSON objects:
1) Final answer: {"answer":"..."}
2) Tool call: {"tool":"read_file","params":{"path":"..."}}
"#;
const ONE_SHOT_REPAIR_PROMPT: &str =
    r#"Return only one JSON object in this format: {"answer":"..."}.
Do not call tools."#;
const INTERACTIVE_REPAIR_PROMPT: &str = r#"You have enough context now.
Return only one JSON object in this format: {"answer":"..."}.
Do not call tools in this turn."#;

pub struct AgentRuntime {
    llm: LlmClient,
    tools: ToolRegistry,
    max_loops: usize,
    max_session_turns: usize,
}

pub(crate) struct AgentSession<'a> {
    runtime: &'a AgentRuntime,
    messages: Vec<ChatMessage>,
}

impl AgentRuntime {
    #[allow(dead_code)]
    pub fn new() -> Self {
        let llm = LlmClient::from_env().expect("failed to initialize LLM client");
        Self::with_llm(llm)
    }

    pub fn with_llm(llm: LlmClient) -> Self {
        let allowed_root = std::env::current_dir().expect("failed to resolve current directory");
        let tools = ToolRegistry::with_default_tools(allowed_root);
        Self {
            llm,
            tools,
            max_loops: 5,
            max_session_turns: 12,
        }
    }

    pub(crate) fn start_session(&self) -> Result<AgentSession<'_>> {
        Ok(AgentSession {
            runtime: self,
            messages: vec![ChatMessage::new("system", self.system_prompt()?)],
        })
    }

    fn system_prompt(&self) -> Result<String> {
        let tool_specs = self.tools.tool_specs();
        let tool_specs_json = serde_json::to_string(&tool_specs)?;
        Ok(format!("{SYSTEM_PROMPT}\n\nAvailable tools:\n{tool_specs_json}"))
    }

    /// 概要:
    /// 1ショット入力に対して、LLM対話ループを回し最終回答を返す。
    ///
    /// # Arguments
    /// - `input`: User prompt from CLI.
    ///
    /// # Returns
    /// - `Result<String>`: Final answer text when successful.
    ///
    /// # Errors
    /// - LLM通信に失敗した場合。
    /// - LLM応答が期待JSON形式でない場合。
    /// - `max_loops` 内で最終回答に到達しない場合。
    pub async fn run_once(&self, input: &str) -> Result<String> {
        let mut session = self.start_session()?;
        session.send_user_input_one_shot(input).await
    }
}

impl AgentSession<'_> {
    pub fn reset(&mut self) -> Result<()> {
        self.messages = vec![ChatMessage::new("system", self.runtime.system_prompt()?)];
        Ok(())
    }

    pub async fn send_user_input(&mut self, input: &str) -> Result<String> {
        self.messages.push(ChatMessage::new("user", input));
        self.enforce_history_limit();
        let mut repaired = false;
        let mut consecutive_tool_calls = 0usize;

        for _ in 0..self.runtime.max_loops {
            let raw = self.runtime.llm.chat(&self.messages).await?;
            match parse_agent_output(&raw)? {
                AgentOutput::Answer { answer } => {
                    consecutive_tool_calls = 0;
                    self.messages.push(ChatMessage::new("assistant", raw));
                    self.enforce_history_limit();
                    return Ok(answer);
                }
                AgentOutput::ToolCall { tool, params } => {
                    consecutive_tool_calls += 1;
                    let observation = match self.runtime.tools.execute(&tool, params) {
                        Ok(output) => output,
                        Err(err) => format!("tool error: {err}"),
                    };
                    self.messages.push(ChatMessage::new("assistant", raw));
                    self.messages.push(ChatMessage::new("tool", observation));
                    self.enforce_history_limit();
                    if consecutive_tool_calls >= 2 && !repaired {
                        self.messages
                            .push(ChatMessage::new("user", INTERACTIVE_REPAIR_PROMPT));
                        self.enforce_history_limit();
                        repaired = true;
                    }
                }
            }
        }

        bail!("agent reached max loop count without final answer")
    }

    async fn send_user_input_one_shot(&mut self, input: &str) -> Result<String> {
        self.messages.push(ChatMessage::new("user", input));
        self.enforce_history_limit();

        let mut repaired = false;
        for _ in 0..self.runtime.max_loops {
            let raw = self.runtime.llm.chat(&self.messages).await?;
            match parse_agent_output(&raw) {
                Ok(AgentOutput::Answer { answer }) => {
                    self.messages.push(ChatMessage::new("assistant", raw));
                    self.enforce_history_limit();
                    return Ok(answer);
                }
                Ok(AgentOutput::ToolCall { .. }) | Err(_) => {
                    self.messages.push(ChatMessage::new("assistant", raw));
                    self.enforce_history_limit();
                    if repaired {
                        bail!(
                            "one-shot response must be a final JSON answer: {{\"answer\":\"...\"}}"
                        );
                    }
                    self.messages
                        .push(ChatMessage::new("user", ONE_SHOT_REPAIR_PROMPT));
                    self.enforce_history_limit();
                    repaired = true;
                }
            }
        }

        bail!("agent reached max loop count without final answer")
    }

    fn enforce_history_limit(&mut self) {
        let max_turns = self.runtime.max_session_turns;
        let user_indices: Vec<usize> = self
            .messages
            .iter()
            .enumerate()
            .filter_map(|(idx, msg)| (msg.role == "user").then_some(idx))
            .collect();
        if user_indices.len() <= max_turns {
            return;
        }

        let keep_from = user_indices[user_indices.len() - max_turns];
        let system = self.messages[0].clone();
        let mut trimmed = Vec::with_capacity(1 + self.messages.len().saturating_sub(keep_from));
        trimmed.push(system);
        trimmed.extend(self.messages[keep_from..].iter().cloned());
        self.messages = trimmed;
    }
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum AgentOutput {
    Answer { answer: String },
    ToolCall {
        tool: String,
        #[serde(default)]
        params: serde_json::Value,
    },
}

fn parse_agent_output(raw: &str) -> Result<AgentOutput> {
    let parsed = serde_json::from_str::<AgentOutput>(raw)?;
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::LlmOverrides;

    fn runtime_with_mock() -> AgentRuntime {
        let overrides = LlmOverrides {
            provider: Some("mock".to_string()),
            endpoint: None,
            model: None,
        };
        let (llm, _) = LlmClient::from_overrides(&overrides).expect("failed to build mock llm");
        AgentRuntime::with_llm(llm)
    }

    #[test]
    fn parse_answer_output() {
        let raw = r#"{"answer":"hello"}"#;
        let parsed = parse_agent_output(raw).expect("failed to parse answer");
        match parsed {
            AgentOutput::Answer { answer } => assert_eq!(answer, "hello"),
            AgentOutput::ToolCall { .. } => panic!("unexpected tool call"),
        }
    }

    #[test]
    fn parse_tool_output() {
        let raw = r#"{"tool":"read_file","params":{"path":"/tmp/a.txt"}}"#;
        let parsed = parse_agent_output(raw).expect("failed to parse tool");
        match parsed {
            AgentOutput::ToolCall { tool, params } => {
                assert_eq!(tool, "read_file");
                assert_eq!(params["path"], "/tmp/a.txt");
            }
            AgentOutput::Answer { .. } => panic!("unexpected answer"),
        }
    }

    #[tokio::test]
    async fn session_send_user_input_returns_answer() {
        let runtime = runtime_with_mock();
        let mut session = runtime.start_session().expect("failed to start session");

        let answer = session
            .send_user_input("hello")
            .await
            .expect("failed to send user input");

        assert_eq!(answer, "Mock answer: hello");
        assert_eq!(session.messages[0].role, "system");
        assert_eq!(session.messages[1].role, "user");
        assert_eq!(session.messages[2].role, "assistant");
    }

    #[tokio::test]
    async fn run_once_repairs_tool_call_to_final_answer() {
        let runtime = runtime_with_mock();
        let answer = runtime
            .run_once("一覧を見せて")
            .await
            .expect("run_once should recover from tool call");
        assert!(answer.contains("Mock answer:"));
    }

    #[tokio::test]
    async fn session_reset_clears_history_to_system_only() {
        let runtime = runtime_with_mock();
        let mut session = runtime.start_session().expect("failed to start session");
        session
            .send_user_input("hello")
            .await
            .expect("failed to send user input");
        assert!(session.messages.len() > 1);

        session.reset().expect("failed to reset session");

        assert_eq!(session.messages.len(), 1);
        assert_eq!(session.messages[0].role, "system");
    }

    #[tokio::test]
    async fn session_history_limit_keeps_recent_turns() {
        let mut runtime = runtime_with_mock();
        runtime.max_session_turns = 2;
        let mut session = runtime.start_session().expect("failed to start session");

        session
            .send_user_input("first")
            .await
            .expect("failed first turn");
        session
            .send_user_input("second")
            .await
            .expect("failed second turn");
        session
            .send_user_input("third")
            .await
            .expect("failed third turn");

        let users: Vec<&str> = session
            .messages
            .iter()
            .filter(|m| m.role == "user")
            .map(|m| m.content.as_str())
            .collect();
        assert_eq!(users, vec!["second", "third"]);
        assert_eq!(session.messages[0].role, "system");
    }
}
