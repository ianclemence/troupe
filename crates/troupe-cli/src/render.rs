//! Small CLI helpers: parsing arguments and rendering flags.

use serde_json::Value;

use troupe_core::TroupeError;

/// Parse `key=value` pairs or a single JSON object. A leading `@` reads the
/// whole arguments object from a file, which avoids shell quoting problems on
/// Windows; a `key=@file.json` value reads that key's value from a file.
pub fn parse_args(args: &[String]) -> Result<Value, TroupeError> {
    if args.is_empty() {
        return Ok(Value::Object(Default::default()));
    }
    if args.len() == 1 {
        let a = args[0].trim();
        if let Some(path) = a.strip_prefix('@') {
            let text = std::fs::read_to_string(path).map_err(|e| TroupeError::invalid(format!("cannot read `{path}`: {e}")))?;
            return serde_json::from_str(&text).map_err(|e| TroupeError::invalid(format!("invalid JSON in {path}: {e}")));
        }
        if a.starts_with('{') {
            return match serde_json::from_str(a) {
                Ok(v) => Ok(v),
                Err(_) => {
                    // A Windows shell can strip the quotes around keys/values;
                    // try a lenient repair before giving up.
                    let repaired = quote_bare_keys(a);
                    serde_json::from_str(&repaired).map_err(|e| {
                        TroupeError::invalid(format!("invalid JSON arguments: {e}; tip: pass @args.json to read the object from a file"))
                    })
                }
            };
        }
    }
    let mut map = serde_json::Map::new();
    for a in args {
        let Some((k, v)) = a.split_once('=') else {
            return Err(TroupeError::invalid(format!("expected key=value, got `{a}`")));
        };
        let value = if let Some(path) = v.strip_prefix('@') {
            // A snapshot ref (`@e3`, `@e12`) is a value, not a file: browser
            // capabilities take it as `target=@e3`. `key=@file.json` still reads
            // a JSON value from a file when that file exists.
            if is_snapshot_ref(path) {
                Value::String(v.to_string())
            } else {
                let text = std::fs::read_to_string(path).map_err(|e| TroupeError::invalid(format!("cannot read `{path}`: {e}")))?;
                serde_json::from_str(&text).map_err(|e| TroupeError::invalid(format!("invalid JSON in {path}: {e}")))?
            }
        } else {
            // Parse the value as JSON when it looks like it; otherwise keep the string.
            serde_json::from_str::<Value>(v).unwrap_or_else(|_| Value::String(v.to_string()))
        };
        map.insert(k.to_string(), value);
    }
    Ok(Value::Object(map))
}

/// Whether the text after `@` is an agent-browser snapshot ref such as `e3`
/// (the `@e3` form is how a ref is written on the command line).
fn is_snapshot_ref(text: &str) -> bool {
    let mut chars = text.chars();
    matches!(chars.next(), Some('e') | Some('E')) && chars.clone().next().is_some() && chars.all(|c| c.is_ascii_digit())
}

pub fn parse_json_opt(s: &Option<String>) -> Result<Value, TroupeError> {
    match s {
        None => Ok(Value::Null),
        Some(text) => {
            let trimmed = text.trim();
            // `@path/to/file.json` reads the JSON from a file, which avoids
            // shell quoting entirely.
            if let Some(path) = trimmed.strip_prefix('@') {
                let text = std::fs::read_to_string(path)
                    .map_err(|e| TroupeError::invalid(format!("cannot read `{path}`: {e}")))?;
                return serde_json::from_str(&text).map_err(|e| TroupeError::invalid(format!("invalid JSON in {path}: {e}")));
            }
            match serde_json::from_str(trimmed) {
                Ok(v) => Ok(v),
                Err(_) => {
                    // On Windows a shell can strip the double quotes around keys
                    // and values. Try a lenient repair, then parse again.
                    let repaired = quote_bare_keys(trimmed);
                    serde_json::from_str(&repaired).map_err(|e| {
                        TroupeError::invalid(format!(
                            "invalid JSON: {e}; got `{trimmed}`. Tip: pass `@file.json` to read it from a file."
                        ))
                    })
                }
            }
        }
    }
}

/// Quote bare object keys and bare string values inside arrays, e.g.
/// `{tone:"x", refs:[https://a]}` -> `{"tone":"x","refs":["https://a"]}`. Only
/// used as a fallback when strict parsing fails; a token that runs into `,`,
/// `}`, `]` or end-of-input and is not already a number/boolean/null is quoted.
fn quote_bare_keys(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut in_string = false;
    let mut at_key_start = false;
    let mut at_value_start = false;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            in_string = !in_string;
            out.push(c);
            i += 1;
            continue;
        }
        if !in_string {
            if c == '{' || c == ',' {
                at_key_start = true;
                out.push(c);
                i += 1;
                continue;
            }
            if c == ':' || c == '[' {
                at_key_start = false;
                at_value_start = true;
                out.push(c);
                i += 1;
                continue;
            }
            if c.is_whitespace() {
                out.push(c);
                i += 1;
                continue;
            }
            if at_key_start && (c.is_alphabetic() || c == '_') {
                let mut j = i;
                while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_' || chars[j] == '-') {
                    j += 1;
                }
                let ident: String = chars[i..j].iter().collect();
                let mut k = j;
                while k < chars.len() && chars[k].is_whitespace() {
                    k += 1;
                }
                if k < chars.len() && chars[k] == ':' {
                    out.push('"');
                    out.push_str(&ident);
                    out.push('"');
                } else {
                    out.push_str(&ident);
                }
                at_key_start = false;
                i = j;
                continue;
            }
            if at_value_start && !matches!(c, '{' | '[' | '"' | '}' | ']' | ',') {
                // Read a bare token to the next delimiter and quote it unless it
                // is a JSON literal.
                let mut j = i;
                while j < chars.len() && !matches!(chars[j], ',' | '}' | ']') {
                    j += 1;
                }
                let token: String = chars[i..j].iter().collect::<String>().trim().to_string();
                at_value_start = false;
                if matches!(token.as_str(), "true" | "false" | "null") || token.parse::<f64>().is_ok() {
                    out.push_str(&token);
                } else {
                    out.push('"');
                    out.push_str(&token);
                    out.push('"');
                }
                i = j;
                continue;
            }
            at_key_start = false;
            at_value_start = false;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Remove null-valued keys from an object, so a merge only touches supplied fields.
pub fn without_nulls(v: Value) -> Value {
    match v {
        Value::Object(map) => Value::Object(map.into_iter().filter(|(_, v)| !v.is_null()).collect()),
        other => other,
    }
}

/// A short flags string for a capability listing.
pub fn flags(c: &Value) -> String {
    let mut out = Vec::new();
    if c.get("requires_approval").and_then(Value::as_bool) == Some(true) {
        out.push("approval");
    }
    if c.get("human_only").and_then(Value::as_bool) == Some(true) {
        out.push("human-only");
    }
    if c.get("agent_safe").and_then(Value::as_bool) == Some(false) {
        out.push("no-agents");
    }
    if c.get("idempotent").and_then(Value::as_bool) == Some(true) {
        out.push("idempotent");
    }
    if out.is_empty() {
        String::new()
    } else {
        format!(" [{}]", out.join(", "))
    }
}
