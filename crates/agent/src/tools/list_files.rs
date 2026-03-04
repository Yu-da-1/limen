use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

use super::Tool;

pub struct ListFilesTool {
    allowed_root: PathBuf,
}

impl ListFilesTool {
    pub fn new(allowed_root: PathBuf) -> Self {
        Self { allowed_root }
    }
}

#[derive(Deserialize)]
struct ListFilesParams {
    dir: String,
}

impl Tool for ListFilesTool {
    fn name(&self) -> &str {
        "list_files"
    }

    fn description(&self) -> &str {
        "List direct children under a directory"
    }

    fn parameters_schema(&self) -> Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "dir": { "type": "string" }
            },
            "required": ["dir"],
            "additionalProperties": false
        })
    }

    /// 概要:
    /// 指定ディレクトリの直下エントリ名を取得し、JSON配列文字列で返す。
    ///
    /// # Arguments
    /// - `params`: Tool call parameters JSON. Expected shape: `{ "dir": "..." }`.
    ///
    /// # Returns
    /// - `Result<String>`: Sorted entry names as a JSON array string.
    ///
    /// # Errors
    /// - 引数JSONが不正な場合。
    /// - パスが許可ルート外の場合。
    /// - ディレクトリ読み取りに失敗した場合。
    fn execute(&self, params: Value) -> Result<String> {
        let params: ListFilesParams = serde_json::from_value(params).context("invalid params")?;
        let dir = resolve_and_check(&self.allowed_root, &params.dir)?;
        let mut entries: Vec<String> = fs::read_dir(&dir)
            .with_context(|| format!("failed to read dir: {}", dir.display()))?
            .map(|entry| {
                let entry = entry.context("failed to read dir entry")?;
                Ok(entry.file_name().to_string_lossy().to_string())
            })
            .collect::<Result<Vec<_>>>()?;
        entries.sort();
        let out = serde_json::to_string(&entries)?;
        Ok(out)
    }
}

/// 概要:
/// ユーザー指定パスを実体パスへ解決し、許可ルート配下かを検証する。
///
/// # Arguments
/// - `allowed_root`: Allowed root directory path.
/// - `user_path`: User-provided directory path (absolute or relative).
///
/// # Returns
/// - `Result<PathBuf>`: Canonicalized target directory path under allowed root.
///
/// # Errors
/// - ルートや対象パスの解決に失敗した場合。
/// - 対象パスが許可ルート外の場合。
fn resolve_and_check(allowed_root: &Path, user_path: &str) -> Result<PathBuf> {
    let root = allowed_root
        .canonicalize()
        .with_context(|| format!("failed to canonicalize root: {}", allowed_root.display()))?;
    let target = PathBuf::from(user_path);
    let resolved = if target.is_absolute() {
        target
    } else {
        root.join(target)
    };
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
        let root = std::env::temp_dir().join(format!("limen_list_files_tool_{ts}"));
        fs::create_dir_all(&root).expect("failed to create root");
        root
    }

    #[test]
    fn list_files_returns_sorted_names() {
        let root = temp_root();
        fs::write(root.join("b.txt"), "b").expect("write b failed");
        fs::write(root.join("a.txt"), "a").expect("write a failed");
        let tool = ListFilesTool::new(root.clone());
        let out = tool
            .execute(serde_json::json!({"dir": root.to_string_lossy()}))
            .expect("list failed");
        assert_eq!(out, r#"["a.txt","b.txt"]"#);
        let _ = fs::remove_dir_all(root);
    }
}
