use anyhow::{Context, Result};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::time::Duration;

use super::ChatMessage;

#[derive(Debug, Clone)]
pub(super) struct HttpLlmClient {
    http: Client,
    endpoint: String,
    model: String,
}

impl HttpLlmClient {
    pub(super) fn new(endpoint: impl Into<String>, model: impl Into<String>) -> Result<Self> {
        let http = Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .context("failed to build reqwest client")?;
        Ok(Self {
            http,
            endpoint: endpoint.into(),
            model: model.into(),
        })
    }

    pub(super) async fn chat(&self, messages: &[ChatMessage]) -> Result<String> {
        let req = ChatCompletionsRequest {
            model: self.model.clone(),
            messages,
            temperature: 0.2,
        };

        let res = self
            .http
            .post(&self.endpoint)
            .json(&req)
            .send()
            .await
            .map_err(|err| format_connection_error(&self.endpoint, &self.model, err))?;

        let status = res.status();
        if !status.is_success() {
            let body = res.text().await.unwrap_or_default();
            anyhow::bail!(format_status_error(
                &self.endpoint,
                &self.model,
                status,
                &body
            ));
        }

        let body: ChatCompletionsResponse = res
            .json()
            .await
            .map_err(|err| format_invalid_response_error(&self.endpoint, err))?;

        let content = body
            .choices
            .first()
            .map(|choice| choice.message.content.clone())
            .context(format_missing_choice_error(&self.endpoint))?;

        Ok(content)
    }
}

fn format_connection_error(endpoint: &str, model: &str, err: reqwest::Error) -> anyhow::Error {
    let hint = if err.is_timeout() {
        "Request timed out. Check llama-server health and current load."
    } else if err.is_connect() {
        "Connection failed. Verify that llama-server is running."
    } else if err.is_builder() {
        "Request build failed. Verify endpoint format."
    } else {
        "Check network reachability."
    };
    anyhow::anyhow!(
        "[Connection Failure] endpoint={endpoint}, model={model}\nCause: {err}\nNext action: {hint}"
    )
}

fn format_status_error(endpoint: &str, model: &str, status: StatusCode, body: &str) -> String {
    let hint = match status {
        StatusCode::NOT_FOUND => {
            "Verify you are calling an OpenAI-compatible `/v1/chat/completions` endpoint."
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            "Verify auth settings (API key/token) or access policy."
        }
        StatusCode::BAD_REQUEST => {
            "Verify model name and request schema match the server implementation."
        }
        _ if status.is_server_error() => "Inference server returned an internal error. Check server logs.",
        _ => "Re-check endpoint and model configuration values.",
    };
    let body_preview = truncate_for_log(body, 300);
    format!(
        "[HTTP Status Error] endpoint={endpoint}, model={model}, status={status}\nbody={body_preview}\nNext action: {hint}"
    )
}

fn format_invalid_response_error(endpoint: &str, err: reqwest::Error) -> anyhow::Error {
    anyhow::anyhow!(
        "[Invalid Response] endpoint={endpoint}\nCause: {err}\nNext action: Verify the inference server returns OpenAI-compatible JSON."
    )
}

fn format_missing_choice_error(endpoint: &str) -> String {
    format!(
        "[Invalid Response] endpoint={endpoint}\nCause: missing choices[0].message.content.\nNext action: Verify the server response schema."
    )
}

fn truncate_for_log(text: &str, max_len: usize) -> &str {
    if text.len() <= max_len {
        return text;
    }
    let idx = text
        .char_indices()
        .map(|(i, _)| i)
        .nth(max_len)
        .unwrap_or(text.len());
    &text[..idx]
}

#[derive(Debug, Serialize)]
struct ChatCompletionsRequest<'a> {
    model: String,
    messages: &'a [ChatMessage],
    temperature: f32,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionsResponse {
    choices: Vec<Choice>,
}

#[derive(Debug, Deserialize)]
struct Choice {
    message: AssistantMessage,
}

#[derive(Debug, Deserialize)]
struct AssistantMessage {
    content: String,
}
