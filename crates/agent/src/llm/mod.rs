mod http;
mod mock;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::env;
use std::path::Path;

use self::http::HttpLlmClient;
use self::mock::MockLlmClient;

#[derive(Debug, Clone, Serialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    /// 概要:
    /// チャットメッセージを生成する。
    ///
    /// # Arguments
    /// - `role`: Message role (`system`, `user`, `assistant`, `tool`).
    /// - `content`: Message body text.
    ///
    /// # Returns
    /// - `Self`: Constructed chat message.
    pub fn new(role: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: content.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LlmClient {
    backend: LlmBackend,
}

#[derive(Debug, Default, Clone)]
pub struct LlmOverrides {
    pub provider: Option<String>,
    pub endpoint: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ResolvedLlmConfig {
    pub provider: String,
    pub endpoint: Option<String>,
    pub model: Option<String>,
    pub inference_mode: String,
}

#[derive(Debug, Clone)]
enum LlmBackend {
    Http(HttpLlmClient),
    Mock(MockLlmClient),
}

impl LlmClient {
    /// 概要:
    /// 指定したエンドポイントとモデル名でHTTPバックエンドのLLMクライアントを生成する。
    ///
    /// # Arguments
    /// - `endpoint`: Chat Completions endpoint URL.
    /// - `model`: Model identifier string.
    ///
    /// # Returns
    /// - `Result<Self>`: Initialized LLM client.
    ///
    /// # Errors
    /// - HTTPクライアント生成に失敗した場合。
    pub fn new(endpoint: impl Into<String>, model: impl Into<String>) -> Result<Self> {
        Ok(Self {
            backend: LlmBackend::Http(HttpLlmClient::new(endpoint, model)?),
        })
    }

    /// 概要:
    /// `config/agent.toml` と環境変数、CLI上書き値から利用するLLMバックエンドを選択して生成する。
    ///
    /// # Arguments
    /// - `overrides`: CLI引数などの上書き設定。優先順位は `overrides > env > config > default`。
    ///
    /// # Returns
    /// - `Result<(Self, ResolvedLlmConfig)>`: Configured LLM client and resolved config.
    ///
    /// # Errors
    /// - 設定ファイルの読み込み/パースに失敗した場合。
    /// - HTTPバックエンド選択時にクライアント初期化が失敗した場合。
    /// - 未対応のプロバイダー名が指定された場合。
    pub fn from_overrides(overrides: &LlmOverrides) -> Result<(Self, ResolvedLlmConfig)> {
        let resolved = Self::resolve_config(overrides)?;
        let client = match resolved.provider.as_str() {
            "mock" => Self {
                backend: LlmBackend::Mock(MockLlmClient),
            },
            "http" => {
                let endpoint = resolved
                    .endpoint
                    .clone()
                    .context("endpoint must be resolved for http provider")?;
                let model = resolved
                    .model
                    .clone()
                    .context("model must be resolved for http provider")?;
                Self::new(endpoint, model)?
            }
            other => anyhow::bail!("unsupported LIMEN_LLM_PROVIDER: {other}"),
        };
        Ok((client, resolved))
    }

    /// 概要:
    /// `config/agent.toml` と環境変数から利用するLLMバックエンドを選択して生成する。
    ///
    /// # Returns
    /// - `Result<Self>`: Configured LLM client.
    ///
    /// # Errors
    /// - 設定ファイルの読み込み/パースに失敗した場合。
    /// - HTTPバックエンド選択時にクライアント初期化が失敗した場合。
    /// - 未対応のプロバイダー名が指定された場合。
    #[allow(dead_code)]
    pub fn from_env() -> Result<Self> {
        let overrides = LlmOverrides::default();
        let (client, _) = Self::from_overrides(&overrides)?;
        Ok(client)
    }

    /// 概要:
    /// `config/agent.toml` と環境変数、CLI上書き値から解決後のLLM設定を返す。
    ///
    /// # Arguments
    /// - `overrides`: CLI引数などの上書き設定。優先順位は `overrides > env > config > default`。
    ///
    /// # Returns
    /// - `Result<ResolvedLlmConfig>`: Resolved provider/endpoint/model configuration.
    ///
    /// # Errors
    /// - 設定ファイルの読み込み/パースに失敗した場合。
    /// - 未対応のプロバイダー名が指定された場合。
    pub fn resolve_config(overrides: &LlmOverrides) -> Result<ResolvedLlmConfig> {
        let file_cfg = LlmSettings::from_toml_path("config/agent.toml")?;
        let provider = overrides
            .provider
            .clone()
            .or_else(|| env::var("LIMEN_LLM_PROVIDER").ok())
            .or_else(|| file_cfg.provider.clone())
            .unwrap_or_else(|| "http".to_string());
        match provider.as_str() {
            "mock" => Ok(ResolvedLlmConfig {
                provider,
                endpoint: None,
                model: None,
                inference_mode: "auto".to_string(),
            }),
            "http" => {
                let inference_mode = env::var("LIMEN_INFERENCE_MODE")
                    .ok()
                    .or_else(|| file_cfg.inference_mode.clone())
                    .unwrap_or_else(|| "auto".to_string());
                let endpoint = overrides
                    .endpoint
                    .clone()
                    .or_else(|| env::var("LIMEN_LLM_ENDPOINT").ok())
                    .or_else(|| file_cfg.endpoint.clone())
                    .unwrap_or_else(|| {
                        "http://127.0.0.1:11434/v1/chat/completions".to_string()
                    });
                let model = overrides
                    .model
                    .clone()
                    .or_else(|| env::var("LIMEN_LLM_MODEL").ok())
                    .or_else(|| file_cfg.model.clone())
                    .unwrap_or_else(|| "Qwen/Qwen3.5-4B-Instruct".to_string());
                Ok(ResolvedLlmConfig {
                    provider,
                    endpoint: Some(endpoint),
                    model: Some(model),
                    inference_mode,
                })
            }
            other => anyhow::bail!("unsupported LIMEN_LLM_PROVIDER: {other}"),
        }
    }

    /// 概要:
    /// Chat Completions APIまたはMockを呼び出し、次のassistant出力文字列を返す。
    ///
    /// # Arguments
    /// - `messages`: Conversation messages to send.
    ///
    /// # Returns
    /// - `Result<String>`: Assistant output string in JSON contract.
    ///
    /// # Errors
    /// - 通信失敗やレスポンス解釈失敗など、バックエンド固有の失敗が発生した場合。
    pub async fn chat(&self, messages: &[ChatMessage]) -> Result<String> {
        match &self.backend {
            LlmBackend::Http(http) => http.chat(messages).await,
            LlmBackend::Mock(mock) => mock.chat(messages),
        }
    }
}

#[derive(Debug, Default)]
struct LlmSettings {
    provider: Option<String>,
    endpoint: Option<String>,
    model: Option<String>,
    inference_mode: Option<String>,
}

impl LlmSettings {
    fn from_toml_path(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if !path.exists() {
            return Ok(Self::default());
        }

        let raw = fs::read_to_string(path)
            .with_context(|| format!("failed to read llm config: {}", path.display()))?;
        let parsed: AgentConfigToml = toml::from_str(&raw)
            .with_context(|| format!("failed to parse toml: {}", path.display()))?;

        let llm = parsed.llm.unwrap_or_default();
        Ok(Self {
            provider: llm.provider,
            endpoint: llm.endpoint,
            model: llm.model,
            inference_mode: llm.inference_mode,
        })
    }
}

#[derive(Debug, Deserialize, Default)]
struct AgentConfigToml {
    #[serde(default)]
    llm: Option<LlmTomlSection>,
}

#[derive(Debug, Deserialize, Default)]
struct LlmTomlSection {
    provider: Option<String>,
    endpoint: Option<String>,
    model: Option<String>,
    inference_mode: Option<String>,
}
