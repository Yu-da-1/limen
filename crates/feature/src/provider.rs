use anyhow::{Context, Result, bail};
use limen_common::FeatureValue;
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

pub trait FeatureProvider {
    fn get_feature(&self, name: &str) -> Result<FeatureValue>;
    fn list_features(&self) -> Result<Vec<String>>;
}

pub struct FileFeatureProvider {
    path: PathBuf,
}

impl FileFeatureProvider {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    fn read_json(&self) -> Result<Value> {
        let raw = fs::read_to_string(&self.path)
            .with_context(|| format!("failed to read feature file: {}", self.path.display()))?;
        let value: Value = serde_json::from_str(&raw)
            .with_context(|| "failed to parse feature json".to_string())?;
        Ok(value)
    }
}

impl FeatureProvider for FileFeatureProvider {
    fn get_feature(&self, name: &str) -> Result<FeatureValue> {
        let json = self.read_json()?;
        let obj = json
            .as_object()
            .context("feature json root must be an object")?;
        let raw = obj
            .get(name)
            .with_context(|| format!("feature not found: {name}"))?;
        feature_value_from_json(raw)
    }

    fn list_features(&self) -> Result<Vec<String>> {
        let json = self.read_json()?;
        let obj = json
            .as_object()
            .context("feature json root must be an object")?;
        let mut keys: Vec<String> = obj.keys().cloned().collect();
        keys.sort();
        Ok(keys)
    }
}

fn feature_value_from_json(v: &Value) -> Result<FeatureValue> {
    match v {
        Value::String(s) => Ok(FeatureValue::String(s.clone())),
        Value::Number(n) => n
            .as_f64()
            .map(FeatureValue::Number)
            .context("number value is not representable as f64"),
        Value::Bool(b) => Ok(FeatureValue::Boolean(*b)),
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let s = item
                    .as_str()
                    .context("array feature supports only string elements")?;
                out.push(s.to_string());
            }
            Ok(FeatureValue::StringArray(out))
        }
        _ => bail!("unsupported feature value type"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn write_temp_json(contents: &str) -> PathBuf {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time before unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("limen_feature_provider_{ts}.json"));
        fs::write(&path, contents).expect("failed to write temp json");
        path
    }

    #[test]
    fn get_feature_parses_supported_types() {
        let path = write_temp_json(
            r#"{
                "name":"alice",
                "age":29,
                "active":true,
                "interests":["tech","music"]
            }"#,
        );
        let provider = FileFeatureProvider::new(&path);

        assert_eq!(
            provider.get_feature("name").expect("missing name"),
            FeatureValue::String("alice".to_string())
        );
        assert_eq!(
            provider.get_feature("age").expect("missing age"),
            FeatureValue::Number(29.0)
        );
        assert_eq!(
            provider.get_feature("active").expect("missing active"),
            FeatureValue::Boolean(true)
        );
        assert_eq!(
            provider
                .get_feature("interests")
                .expect("missing interests"),
            FeatureValue::StringArray(vec!["tech".to_string(), "music".to_string()])
        );

        let _ = fs::remove_file(path);
    }

    #[test]
    fn list_features_returns_sorted_keys() {
        let path = write_temp_json(r#"{"z":"v","a":"v","m":"v"}"#);
        let provider = FileFeatureProvider::new(&path);
        let keys = provider.list_features().expect("failed to list keys");
        assert_eq!(
            keys,
            vec!["a".to_string(), "m".to_string(), "z".to_string()]
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn get_feature_rejects_non_string_array() {
        let path = write_temp_json(r#"{"invalid":[1,2,3]}"#);
        let provider = FileFeatureProvider::new(&path);
        let err = provider
            .get_feature("invalid")
            .expect_err("expected conversion error");
        assert!(
            err.to_string()
                .contains("array feature supports only string elements")
        );
        let _ = fs::remove_file(path);
    }
}
