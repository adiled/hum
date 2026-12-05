use serde_json::Value;
use std::collections::BTreeMap;

pub fn canonical_bytes(line: &Value) -> Vec<u8> {
    let signed: BTreeMap<&str, Value> = match line {
        Value::Object(fields) => fields
            .iter()
            .filter(|(key, _)| key.as_str() != "sig")
            .map(|(key, value)| (key.as_str(), sorted(value)))
            .collect(),
        other => return serde_json::to_vec(&sorted(other)).expect("canonical serialization"),
    };
    serde_json::to_vec(&signed).expect("canonical serialization")
}

fn sorted(value: &Value) -> Value {
    match value {
        Value::Object(fields) => {
            let by_key: BTreeMap<&String, Value> = fields.iter().map(|(key, v)| (key, sorted(v))).collect();
            Value::Object(by_key.into_iter().map(|(key, v)| (key.clone(), v)).collect())
        }
        Value::Array(items) => Value::Array(items.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

pub fn canonical_bytes_of(sustained: &crate::Sustained) -> Vec<u8> {
    canonical_bytes(&serde_json::to_value(sustained).expect("a sustained tone is JSON"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn map_key_order_is_normalized() {
        let a = canonical_bytes(&json!({"b": 1, "a": 2, "c": 3}));
        let b = canonical_bytes(&json!({"a": 2, "c": 3, "b": 1}));
        let c = canonical_bytes(&json!({"c": 3, "b": 1, "a": 2}));
        assert_eq!(a, b);
        assert_eq!(b, c);
    }

    #[test]
    fn nested_maps_sorted() {
        let a = canonical_bytes(&json!({"x": {"b": 1, "a": 2}}));
        let b = canonical_bytes(&json!({"x": {"a": 2, "b": 1}}));
        assert_eq!(a, b);
    }

    #[test]
    fn its_own_sig_is_left_out() {
        let with_sig = canonical_bytes(&json!({"a": 1, "sig": "deadbeef"}));
        let without = canonical_bytes(&json!({"a": 1}));
        assert_eq!(with_sig, without);
    }

    #[test]
    fn a_sig_inside_the_tone_is_signed_like_anything_else() {
        let one = canonical_bytes(&json!({"tone": {"sig": "aa"}, "sig": "x"}));
        let other = canonical_bytes(&json!({"tone": {"sig": "bb"}, "sig": "x"}));
        assert_ne!(one, other);
    }

    #[test]
    fn arrays_preserve_order() {
        let a = canonical_bytes(&json!([3, 1, 2]));
        let b = canonical_bytes(&json!([3, 1, 2]));
        let c = canonical_bytes(&json!([1, 2, 3]));
        assert_eq!(a, b);
        assert_ne!(a, c);
    }
}
