//! A small validator for the JSON Schemas troupe itself generates.
//!
//! It covers the constructs our argument structs use: object, required,
//! additionalProperties: false, properties, type, enum, and nested objects.
//! It is deliberately not a general JSON Schema engine; a schema it cannot
//! understand is treated permissively for that keyword so that an upgrade of
//! `schemars` does not break dispatch.

use serde_json::Value;

use crate::error::{Result, TroupeError};

pub fn validate(schema: &Value, value: &Value) -> Result<()> {
    let mut errors = Vec::new();
    check(schema, value, "$", &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(TroupeError::invalid(errors.join("; ")))
    }
}

fn check(schema: &Value, value: &Value, path: &str, errors: &mut Vec<String>) {
    let Some(obj) = schema.as_object() else { return };

    if let Some(ty) = obj.get("type").and_then(Value::as_str) {
        let ok = match ty {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "integer" => value.is_i64() || value.is_u64(),
            "number" => value.is_number(),
            "boolean" => value.is_boolean(),
            "null" => value.is_null(),
            _ => true,
        };
        if !ok {
            errors.push(format!("{path}: expected {ty}"));
            return;
        }
    }

    if let Some(enum_values) = obj.get("enum").and_then(Value::as_array) {
        if !enum_values.iter().any(|e| e == value) {
            errors.push(format!("{path}: must be one of {enum_values:?}"));
        }
    }

    if let (Some(props), Some(map)) = (obj.get("properties").and_then(Value::as_object), value.as_object()) {
        if let Some(required) = obj.get("required").and_then(Value::as_array) {
            for r in required.iter().filter_map(Value::as_str) {
                if !map.contains_key(r) {
                    errors.push(format!("{path}.{r}: required"));
                }
            }
        }
        let closed = obj.get("additionalProperties") == Some(&Value::Bool(false));
        for (k, v) in map {
            match props.get(k) {
                Some(subschema) => check(subschema, v, &format!("{path}.{k}"), errors),
                None if closed => errors.push(format!("{path}.{k}: unknown argument")),
                None => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn type_enum_and_required_are_enforced() {
        let schema = json!({
            "type": "object",
            "properties": {
                "prompt": {"type": "string"},
                "count": {"type": "integer"},
                "kind": {"type": "string", "enum": ["image", "video"]}
            },
            "required": ["prompt"],
            "additionalProperties": false
        });
        assert!(validate(&schema, &json!({"prompt": "hi", "kind": "image"})).is_ok());
        assert!(validate(&schema, &json!({"count": 1})).is_err());
        assert!(validate(&schema, &json!({"prompt": 1})).is_err());
        assert!(validate(&schema, &json!({"prompt": "x", "kind": "audio"})).is_err());
        assert!(validate(&schema, &json!({"prompt": "x", "typo": 1})).is_err());
    }
}
