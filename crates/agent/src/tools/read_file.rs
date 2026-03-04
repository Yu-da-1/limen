use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

use super::Tool;

pub struct ReadFileTool {
    allowed_root: PathBuf,
}

impl ReadFileTool {
    pub fn new(allowed_root: PathBuf) -> Self {
        Self { allowed_root }
    }
}

#[derive(Deserialize)]
struct ReadFileParams {
    path: String,
}

impl Tool for ReadFileTool {
    fn name(&self) -> &str {
        "read_file"
    }

    fn description(&self) -> &str {
        "Read UTF-8 text file from allowed root"
    }

    fn parameters_schema(&self) -> Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" }
            },
            "required": ["path"],
            "additionalProperties": false
        })
    }

    /// 概要:
    /// 指定されたファイルを読み取り、内容を文字列として返す。
    ///
    /// # Arguments
    /// - `params`: Tool call parameters JSON. Expected shape: `{ "path": "..." }`.
    ///
    /// # Returns
    /// - `Result<String>`: File contents when successful.
    ///
    /// # Errors
    /// - 引数JSONが不正な場合。
    /// - パスが許可ルート外の場合。
    /// - ファイル解決や読み取りに失敗した場合。
    fn execute(&self, params: Value) -> Result<String> {
        // LLMからの生JSON引数を型付きに変換し、入力ミスを早期に弾く。
        let params: ReadFileParams = serde_json::from_value(params).context("invalid params")?;
        // パスの正規化とルート内チェックをまとめて行う。
        let target = resolve_and_check(&self.allowed_root, &params.path)?;
        // 許可されたファイルのみ読み取り、内容をそのまま観測値として返す。
        let contents = fs::read_to_string(&target)
            .with_context(|| format!("failed to read file: {}", target.display()))?;
        Ok(contents)
    }
}

/// 概要:
/// ユーザー指定パスを実体パスへ解決し、許可ルート配下かを検証する。
///
/// # Arguments
/// - `allowed_root`: Allowed root directory path.
/// - `user_path`: User-provided path (absolute or relative).
///
/// # Returns
/// - `Result<PathBuf>`: Canonicalized target path under allowed root.
///
/// # Errors
/// - ルートや対象パスの解決に失敗した場合。
/// - 対象パスが許可ルート外の場合。
fn resolve_and_check(allowed_root: &Path, user_path: &str) -> Result<PathBuf> {
    // ルートを実体パス化して、相対参照やシンボリックリンク揺れを吸収する。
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
    // 解決後の実体パスが許可ルート外なら拒否する。
    let canonical = resolved
        .canonicalize()
        .with_context(|| format!("failed to resolve target path: {}", resolved.display()))?;
    if !canonical.starts_with(&root) {
        bail!("path is outside allowed root");
    }
    Ok(canonical)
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
        let root = std::env::temp_dir().join(format!("limen_read_file_tool_{ts}"));
        fs::create_dir_all(&root).expect("failed to create root");
        root
    }

    #[test]
    fn read_file_returns_contents() {
        let root = temp_root();
        let file = root.join("a.txt");
        fs::write(&file, "hello").expect("write failed");
        let tool = ReadFileTool::new(root.clone());
        let out = tool
            .execute(serde_json::json!({"path": file.to_string_lossy()}))
            .expect("read failed");
        assert_eq!(out, "hello");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn read_file_rejects_outside_root() {
        let root = temp_root();
        let tool = ReadFileTool::new(root.clone());
        let out = tool.execute(serde_json::json!({"path": "/etc/hosts"}));
        assert!(out.is_err());
        let _ = fs::remove_dir_all(root);
    }
}
