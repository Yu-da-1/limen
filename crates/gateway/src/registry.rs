use anyhow::{Context, Result};
use limen_common::segment::SegmentDef;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub struct SegmentRegistry {
    defs: HashMap<String, SegmentDef>,
}

impl SegmentRegistry {
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self> {
        let raw = fs::read_to_string(path.as_ref()).with_context(|| {
            format!(
                "failed to read segment file: {}",
                path.as_ref().to_string_lossy()
            )
        })?;
        let defs_vec: Vec<SegmentDef> =
            serde_json::from_str(&raw).context("failed to parse segments json")?;
        let defs = defs_vec
            .into_iter()
            .map(|def| (def.id.clone(), def))
            .collect();
        Ok(Self { defs })
    }

    pub fn get(&self, segment_id: &str) -> Option<&SegmentDef> {
        self.defs.get(segment_id)
    }

    pub fn list_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.defs.keys().cloned().collect();
        ids.sort();
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn write_temp_file(contents: &str) -> PathBuf {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time before unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("limen_registry_{ts}.json"));
        fs::write(&path, contents).expect("failed to write temp file");
        path
    }

    #[test]
    fn from_path_loads_segments_and_get_works() {
        let path = write_temp_file(
            r#"[
                {"id":"seg_b","description":"B","rules":[]},
                {"id":"seg_a","description":"A","rules":[]}
            ]"#,
        );

        let registry = SegmentRegistry::from_path(&path).expect("failed to load registry");
        let seg_a = registry.get("seg_a").expect("seg_a should exist");
        assert_eq!(seg_a.description, "A");
        assert!(registry.get("not_found").is_none());

        let _ = fs::remove_file(path);
    }

    #[test]
    fn list_ids_returns_sorted_ids() {
        let path = write_temp_file(
            r#"[
                {"id":"seg_c","description":"C","rules":[]},
                {"id":"seg_a","description":"A","rules":[]},
                {"id":"seg_b","description":"B","rules":[]}
            ]"#,
        );

        let registry = SegmentRegistry::from_path(&path).expect("failed to load registry");
        assert_eq!(
            registry.list_ids(),
            vec![
                "seg_a".to_string(),
                "seg_b".to_string(),
                "seg_c".to_string()
            ]
        );

        let _ = fs::remove_file(path);
    }

    #[test]
    fn from_path_returns_error_for_invalid_json() {
        let path = write_temp_file(r#"{"id":"invalid-root-object"}"#);
        let result = SegmentRegistry::from_path(&path);
        assert!(result.is_err(), "expected parse error");
        let _ = fs::remove_file(path);
    }
}
