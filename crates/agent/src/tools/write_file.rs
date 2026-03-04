use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

use super::Tool;

pub struct WriteFileTool {
    allowed_root: PathBuf,
}

impl WriteFileTool {
    pub fn new(allowed_root: PathBuf) -> Self {
        Self { allowed_root }
    }
}

#[derive(Deserialize)]
struct WriteFileParams {
    path: String,
    content: String,
}

impl Tool for WriteFileTool {
    fn name(&self) -> &str {
        "write_file"
    }

    fn description(&self) -> &str {
        "Write UTF-8 text file under allowed root"
    }

    fn parameters_schema(&self) -> Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "content": { "type": "string" }
            },
            "required": ["path", "content"],
            "additionalProperties": false
        })
    }

    /// 概要:
    /// 指定されたパスに文字列を書き込み、保存先をメッセージで返す。
    ///
    /// # Arguments
    /// - `params`: Tool call parameters JSON. Expected shape: `{ "path": "...", "content": "..." }`.
    ///
    /// # Returns
    /// - `Result<String>`: Write result message including target path.
    ///
    /// # Errors
    /// - 引数JSONが不正な場合。
    /// - パスが許可ルート外の場合。
    /// - 親ディレクトリ作成や書き込みに失敗した場合。
    fn execute(&self, params: Value) -> Result<String> {
        // LLMからの生JSON引数を型付きに変換し、入力ミスを早期に弾く。
        let params: WriteFileParams = serde_json::from_value(params).context("invalid params")?;
        // 書き込み先を解決し、許可ルート外への書き込みを防止する。
        let target = resolve_for_write(&self.allowed_root, &params.path)?;
        // 親ディレクトリがなければ作成してから書き込む。
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create parent dir: {}", parent.display()))?;
        }
        // 実際の書き込みを行い、保存先を観測メッセージとして返す。
        fs::write(&target, params.content)
            .with_context(|| format!("failed to write file: {}", target.display()))?;
        Ok(format!("written: {}", target.display()))
    }
}

/// 概要:
/// 書き込み先パスを解決し、許可ルート配下かを検証する。
/// 未作成ディレクトリ配下への書き込みを想定し、存在する親まで遡って判定する。
///
/// # Arguments
/// - `allowed_root`: Allowed root directory path.
/// - `user_path`: User-provided path (absolute or relative).
///
/// # Returns
/// - `Result<PathBuf>`: Resolved write target path.
///
/// # Errors
/// - ルートや親パスの解決に失敗した場合。
/// - 書き込み先が許可ルート外の場合。
fn resolve_for_write(allowed_root: &Path, user_path: &str) -> Result<PathBuf> {
    // ルートを実体パス化して、比較の基準を一意にする。
    let root = allowed_root
        .canonicalize()
        .with_context(|| format!("failed to canonicalize root: {}", allowed_root.display()))?;
    let target = PathBuf::from(user_path);
    // 相対パスは許可ルート配下として解決する。
    let resolved = if target.is_absolute() {
        target
    } else {
        root.join(target)
    };
    // 未作成ディレクトリにも書けるよう、存在する親まで遡って検証する。
    let base = resolved.parent().unwrap_or(&resolved);
    let mut cursor = base.to_path_buf();
    while !cursor.exists() {
        if !cursor.pop() {
            bail!("failed to resolve parent path: {}", base.display());
        }
    }
    let base_canonical = cursor
        .canonicalize()
        .with_context(|| format!("failed to resolve parent path: {}", base.display()))?;
    // 既存の親が許可ルート外なら、その配下への書き込みは拒否する。
    if !base_canonical.starts_with(&root) {
        bail!("path is outside allowed root");
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root() -> PathBuf {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time error")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("limen_write_file_tool_{ts}"));
        fs::create_dir_all(&root).expect("failed to create root");
        root
    }

    #[test]
    fn write_file_creates_file() {
        let root = temp_root();
        let file = root.join("nested/out.txt");
        let tool = WriteFileTool::new(root.clone());
        let _ = tool
            .execute(serde_json::json!({
                "path": file.to_string_lossy(),
                "content": "hello"
            }))
            .expect("write failed");
        let saved = fs::read_to_string(file).expect("read failed");
        assert_eq!(saved, "hello");
        let _ = fs::remove_dir_all(root);
    }
}
