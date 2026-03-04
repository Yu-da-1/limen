use crate::provider::FeatureProvider;
use anyhow::{Result, bail};
use limen_common::{FeatureValue, RuleOp, SegmentDef, SegmentRule};

/// 概要:
/// Segment定義の全ルールを評価し、すべて一致した場合に `true` を返す。
///
/// # Arguments
/// - `def`: Segment definition to evaluate.
/// - `provider`: Feature provider used to resolve feature values.
///
/// # Returns
/// - `Result<bool>`: `true` when all rules match, otherwise `false`.
///
/// # Errors
/// - Feature取得に失敗した場合。
/// - 比較対象の型が演算子と互換でない場合。
pub fn evaluate_segment(def: &SegmentDef, provider: &dyn FeatureProvider) -> Result<bool> {
    for rule in &def.rules {
        if !evaluate_rule(rule, provider)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn evaluate_rule(rule: &SegmentRule, provider: &dyn FeatureProvider) -> Result<bool> {
    let actual = provider.get_feature(&rule.feature)?;
    compare_values(&actual, &rule.value, rule.op)
}

fn compare_values(actual: &FeatureValue, expected: &FeatureValue, op: RuleOp) -> Result<bool> {
    match op {
        RuleOp::Eq => Ok(actual == expected),
        RuleOp::Neq => Ok(actual != expected),
        RuleOp::Contains => contains(actual, expected),
        RuleOp::Gt => compare_number(actual, expected, |a, b| a > b),
        RuleOp::Gte => compare_number(actual, expected, |a, b| a >= b),
        RuleOp::Lt => compare_number(actual, expected, |a, b| a < b),
        RuleOp::Lte => compare_number(actual, expected, |a, b| a <= b),
    }
}

fn compare_number(
    actual: &FeatureValue,
    expected: &FeatureValue,
    cmp: impl Fn(f64, f64) -> bool,
) -> Result<bool> {
    match (actual, expected) {
        (FeatureValue::Number(a), FeatureValue::Number(b)) => Ok(cmp(*a, *b)),
        _ => bail!("numeric comparison requires Number vs Number"),
    }
}

fn contains(actual: &FeatureValue, expected: &FeatureValue) -> Result<bool> {
    match (actual, expected) {
        (FeatureValue::String(a), FeatureValue::String(b)) => Ok(a.contains(b)),
        (FeatureValue::StringArray(arr), FeatureValue::String(value)) => {
            Ok(arr.iter().any(|item| item == value))
        }
        (FeatureValue::StringArray(arr), FeatureValue::StringArray(values)) => Ok(values
            .iter()
            .all(|value| arr.iter().any(|item| item == value))),
        _ => bail!("contains is supported for String/String and StringArray"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct InMemoryProvider {
        values: HashMap<String, FeatureValue>,
    }

    impl FeatureProvider for InMemoryProvider {
        fn get_feature(&self, name: &str) -> Result<FeatureValue> {
            self.values
                .get(name)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("feature not found: {name}"))
        }

        fn list_features(&self) -> Result<Vec<String>> {
            Ok(self.values.keys().cloned().collect())
        }
    }

    fn sample_segment(rules: Vec<SegmentRule>) -> SegmentDef {
        SegmentDef {
            id: "sample".to_string(),
            description: "sample segment".to_string(),
            rules,
        }
    }

    #[test]
    fn evaluate_segment_returns_true_when_all_rules_match() {
        let mut values = HashMap::new();
        values.insert("age".to_string(), FeatureValue::Number(30.0));
        values.insert(
            "interests".to_string(),
            FeatureValue::StringArray(vec!["tech".to_string(), "music".to_string()]),
        );
        let provider = InMemoryProvider { values };
        let seg = sample_segment(vec![
            SegmentRule {
                feature: "age".to_string(),
                op: RuleOp::Gte,
                value: FeatureValue::Number(25.0),
            },
            SegmentRule {
                feature: "interests".to_string(),
                op: RuleOp::Contains,
                value: FeatureValue::String("tech".to_string()),
            },
        ]);

        let matched = evaluate_segment(&seg, &provider).expect("evaluation failed");
        assert!(matched);
    }

    #[test]
    fn evaluate_segment_returns_false_on_first_non_match() {
        let mut values = HashMap::new();
        values.insert("age".to_string(), FeatureValue::Number(20.0));
        let provider = InMemoryProvider { values };
        let seg = sample_segment(vec![SegmentRule {
            feature: "age".to_string(),
            op: RuleOp::Gt,
            value: FeatureValue::Number(21.0),
        }]);

        let matched = evaluate_segment(&seg, &provider).expect("evaluation failed");
        assert!(!matched);
    }

    #[test]
    fn evaluate_segment_returns_error_on_invalid_contains_types() {
        let mut values = HashMap::new();
        values.insert("age".to_string(), FeatureValue::Number(30.0));
        let provider = InMemoryProvider { values };
        let seg = sample_segment(vec![SegmentRule {
            feature: "age".to_string(),
            op: RuleOp::Contains,
            value: FeatureValue::Number(30.0),
        }]);

        let err = evaluate_segment(&seg, &provider).expect_err("expected type mismatch");
        assert!(err.to_string().contains("contains is supported"));
    }
}
