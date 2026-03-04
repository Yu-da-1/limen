use anyhow::{Context, Result};
use reqwest::Client;
use std::env;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Child;
use tokio::process::Command;
use tokio::time::{Instant, sleep};

use crate::llm::ResolvedLlmConfig;

pub struct InferenceServerGuard {
    child: Option<Child>,
}

impl Drop for InferenceServerGuard {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.start_kill();
        }
    }
}

pub async fn ensure_local_http_inference(
    resolved: &ResolvedLlmConfig,
) -> Result<Option<InferenceServerGuard>> {
    // Auto-start is limited to local http endpoints only.
    if resolved.provider != "http" {
        return Ok(None);
    }
    let configured_mode = InferenceMode::from_raw(&resolved.inference_mode)?;
    let inference_mode = resolve_inference_mode(configured_mode);

    let endpoint = resolved
        .endpoint
        .as_deref()
        .context("[Startup Failure] Cause: missing endpoint for http provider.")?;

    if !is_local_endpoint(endpoint) {
        if inference_mode == InferenceMode::Vm {
            anyhow::bail!(
                "[Startup Failure] Cause: vm mode requires local endpoint (127.0.0.1/localhost).\nNext action: Set llm.endpoint to local loopback in config/agent.toml."
            );
        }
        return Ok(None);
    }

    if is_endpoint_ready(endpoint).await {
        return Ok(None);
    }

    let settings = InferenceLaunchSettings::from_mode(inference_mode)?;
    let (host, port) = parse_host_port(endpoint).unwrap_or(("127.0.0.1".to_string(), 11434));
    let mut cmd = Command::new(&settings.binary_path);
    cmd.arg("--host")
        .arg(&host)
        .arg("--port")
        .arg(port.to_string())
        .arg("--model")
        .arg(&settings.model_path)
        .arg("--ctx-size")
        .arg(settings.ctx_size.to_string())
        .arg("--temp")
        .arg(settings.temperature.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let child = cmd.spawn().map_err(|err| {
        anyhow::anyhow!(
            "[Startup Failure] Cause: failed to spawn llama-server binary.\nDetails: {err}\nNext action: Verify LIMEN_INFERENCE_BIN or bundled binary path exists and is executable."
        )
    })?;

    let guard = InferenceServerGuard { child: Some(child) };
    // Wait for readiness so runtime requests do not race server startup.
    let deadline = Instant::now() + Duration::from_secs(settings.startup_timeout_secs);
    while Instant::now() < deadline {
        if is_endpoint_ready(endpoint).await {
            return Ok(Some(guard));
        }
        sleep(Duration::from_millis(250)).await;
    }

    anyhow::bail!(
        "[Startup Failure] Cause: llama-server did not become ready in {}s.\nNext action: Verify model file path and server startup logs.",
        settings.startup_timeout_secs
    )
}

#[derive(Debug)]
struct InferenceLaunchSettings {
    binary_path: String,
    model_path: String,
    ctx_size: u32,
    temperature: f32,
    startup_timeout_secs: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InferenceMode {
    Auto,
    Vm,
    Host,
}

impl InferenceMode {
    fn from_raw(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "vm" => Ok(Self::Vm),
            "host" => Ok(Self::Host),
            other => anyhow::bail!(
                "[Startup Failure] Cause: unsupported inference_mode '{other}'.\nNext action: Use one of: auto | vm | host."
            ),
        }
    }
}

fn resolve_inference_mode(configured: InferenceMode) -> InferenceMode {
    match configured {
        InferenceMode::Auto => {
            if Path::new("/opt/limen/bin/llama-server").exists() {
                InferenceMode::Vm
            } else {
                InferenceMode::Host
            }
        }
        mode => mode,
    }
}

impl InferenceLaunchSettings {
    fn from_mode(mode: InferenceMode) -> Result<Self> {
        let (default_bin, default_model) = match mode {
            InferenceMode::Vm => (
                "/opt/limen/bin/llama-server".to_string(),
                "/opt/limen/models/qwen3.5-4b-instruct-q4_k_m.gguf".to_string(),
            ),
            InferenceMode::Host => {
                let model_path =
                    env::var("LIMEN_INFERENCE_MODEL_PATH").map_err(|_| {
                        anyhow::anyhow!(
                            "[Startup Failure] Cause: missing LIMEN_INFERENCE_MODEL_PATH in host mode.\nNext action: Export LIMEN_INFERENCE_MODEL_PATH to local GGUF path."
                        )
                    })?;
                ("llama-server".to_string(), model_path)
            }
            InferenceMode::Auto => {
                anyhow::bail!("internal error: unresolved auto mode");
            }
        };

        Ok(Self {
            binary_path: env::var("LIMEN_INFERENCE_BIN").unwrap_or(default_bin),
            model_path: env::var("LIMEN_INFERENCE_MODEL_PATH").unwrap_or(default_model),
            ctx_size: env::var("LIMEN_INFERENCE_CTX_SIZE")
                .ok()
                .and_then(|raw| raw.parse::<u32>().ok())
                .unwrap_or(8192),
            temperature: env::var("LIMEN_INFERENCE_TEMP")
                .ok()
                .and_then(|raw| raw.parse::<f32>().ok())
                .unwrap_or(0.2),
            startup_timeout_secs: env::var("LIMEN_INFERENCE_STARTUP_TIMEOUT_SECS")
                .ok()
                .and_then(|raw| raw.parse::<u64>().ok())
                .unwrap_or(30),
        })
    }
}

fn is_local_endpoint(endpoint: &str) -> bool {
    endpoint.starts_with("http://127.0.0.1:") || endpoint.starts_with("http://localhost:")
}

fn parse_host_port(endpoint: &str) -> Option<(String, u16)> {
    let without_scheme = endpoint.strip_prefix("http://")?;
    let authority = without_scheme.split('/').next()?;
    let (host, port_str) = authority.rsplit_once(':')?;
    let port = port_str.parse::<u16>().ok()?;
    Some((host.to_string(), port))
}

async fn is_endpoint_ready(endpoint: &str) -> bool {
    let client = match Client::builder().timeout(Duration::from_secs(1)).build() {
        Ok(client) => client,
        Err(_) => return false,
    };
    let base = endpoint_base(endpoint);
    // Prefer /health, then fallback to /v1/models for compatibility.
    is_ready_on(&client, &format!("{base}/health")).await
        || is_ready_on(&client, &format!("{base}/v1/models")).await
}

fn endpoint_base(endpoint: &str) -> String {
    if let Some(base) = endpoint.strip_suffix("/v1/chat/completions") {
        return base.to_string();
    }
    endpoint.trim_end_matches('/').to_string()
}

async fn is_ready_on(client: &Client, url: &str) -> bool {
    client
        .get(url)
        .send()
        .await
        .map(|res| res.status().is_success())
        .unwrap_or(false)
}
