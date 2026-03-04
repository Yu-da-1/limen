use anyhow::Result;
use serde_json::json;

use super::ChatMessage;

#[derive(Debug, Clone)]
pub(super) struct MockLlmClient;

impl MockLlmClient {
    pub(super) fn chat(&self, messages: &[ChatMessage]) -> Result<String> {
        let last_tool = messages.iter().rev().find(|m| m.role == "tool");
        if let Some(tool_msg) = last_tool {
            return Ok(json!({
                "answer": format!("Mock final answer based on tool output: {}", tool_msg.content)
            })
            .to_string());
        }

        let last_user = messages
            .iter()
            .rev()
            .find(|m| m.role == "user")
            .map(|m| m.content.as_str())
            .unwrap_or("");

        if last_user.contains("list") || last_user.contains("一覧") {
            return Ok(json!({
                "tool": "list_files",
                "params": { "dir": "." }
            })
            .to_string());
        }

        if last_user.contains("read") || last_user.contains("読") {
            return Ok(json!({
                "tool": "read_file",
                "params": { "path": "config/segments.json" }
            })
            .to_string());
        }

        Ok(json!({
            "answer": format!("Mock answer: {}", last_user)
        })
        .to_string())
    }
}
