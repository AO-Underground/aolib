//! FantaCode wire-format walker, driven by JSON Schema.
//!
//! One positional slot per top-level property (skipping `$header`, which the
//! framing layer carries). Per-property semantics come from the schema:
//!
//! - `string`: escape/unescape the chat metacharacters
//! - `number`/`integer`: decimal token
//! - `boolean`: `"1"` / `"0"`
//! - `object`: recurse, sub-tokens joined by `&` (or `x-fanta-separator`);
//!   `x-wire-bits` packs an object into one integer slot
//! - `array`: greedy; consumes all remaining slots at the top level
//! - `const`: emitted as the const value; decode consumes the slot
//! - `$ref` to an enum with `x-wire-ints`: the legacy integer token
//! - `x-fanta-suffix-of`: packs a trailing `^`-joined suffix onto a sibling
//!
//! Packets carrying `x-fanta-codec` delegate the whole FantaCode form to the
//! matching entry in [`crate::codecs`].

use serde_json::{Map, Value};

use crate::error::Error;
use crate::schema::resolve_ref;

/// Escapes the FantaCode chat metacharacters.
pub fn escape_fanta(text: &str) -> String {
    text.replace('#', "<num>")
        .replace('&', "<and>")
        .replace('%', "<percent>")
        .replace('$', "<dollar>")
}

/// Reverses [`escape_fanta`].
pub fn unescape_fanta(text: &str) -> String {
    text.replace("<num>", "#")
        .replace("<and>", "&")
        .replace("<percent>", "%")
        .replace("<dollar>", "$")
}

/// A bypass codec for packets whose wire form the generic walker can't express.
pub trait FantaCodec: Send + Sync {
    /// Encodes the packet to positional args (no header, no trailing `%`).
    fn encode_fanta(&self, packet: &Map<String, Value>) -> Result<Vec<String>, Error>;
    /// Decodes positional args back into the packet fields.
    fn decode_fanta(&self, args: &[String]) -> Result<Map<String, Value>, Error>;
}

fn codec(name: &str) -> Result<&'static dyn FantaCodec, Error> {
    match name {
        "ARUP" => Ok(&crate::codecs::arup::ARUP),
        "RT" => Ok(&crate::codecs::rt::RT),
        other => Err(Error::new(format!(
            "fanta: no codec registered as '{other}'"
        ))),
    }
}

fn json_type(schema: &Value) -> Option<&str> {
    match schema.get("type") {
        Some(Value::String(kind)) => Some(kind.as_str()),
        Some(Value::Array(kinds)) => kinds.first().and_then(Value::as_str),
        _ => None,
    }
}

fn wire_ints(schema: &Value) -> Option<(&Vec<Value>, &Vec<Value>)> {
    let ints = schema.get("x-wire-ints").and_then(Value::as_array)?;
    let values = schema.get("enum").and_then(Value::as_array)?;
    Some((values, ints))
}

fn wire_bits(schema: &Value) -> Option<&Vec<Value>> {
    schema.get("x-wire-bits").and_then(Value::as_array)
}

/// Encodes a `x-wire-ints` enum value to its legacy integer token.
fn wire_int_of(schema: &Value, value: &Value) -> Result<Option<String>, Error> {
    let Some((values, ints)) = wire_ints(schema) else {
        return Ok(None);
    };
    if let Some(index) = values.iter().position(|candidate| candidate == value) {
        if let Some(int) = ints.get(index).and_then(Value::as_i64) {
            return Ok(Some(int.to_string()));
        }
    }
    let name = schema.get("$id").and_then(Value::as_str).unwrap_or("");
    Err(Error::new(format!(
        "fanta: value {value} is not a member of the enum {name}"
    )))
}

/// Decodes a legacy integer token back to its `x-wire-ints` enum string.
fn enum_from_wire_int(schema: &Value, token: &str, name: &str) -> Result<Option<Value>, Error> {
    let Some((values, ints)) = wire_ints(schema) else {
        return Ok(None);
    };
    let number = js_number(token);
    if number.is_nan() || number.fract() != 0.0 {
        return Err(Error::new(format!(
            "Invalid enum wire value for field '{name}': {token:?}"
        )));
    }
    let index = ints
        .iter()
        .position(|candidate| candidate.as_i64() == Some(number as i64));
    match index {
        Some(index) => Ok(values.get(index).cloned()),
        None => Err(Error::new(format!(
            "Invalid enum wire value for field '{name}': {token:?}"
        ))),
    }
}

fn suffix_of<'a>(props: &'a Map<String, Value>, base: &str) -> Option<(&'a String, &'a Value)> {
    props
        .iter()
        .find(|(_, sub)| sub.get("x-fanta-suffix-of").and_then(Value::as_str) == Some(base))
}

fn default_for(schema: &Value) -> Value {
    if let Some(default) = schema.get("default") {
        return default.clone();
    }
    match json_type(schema) {
        Some("string") => Value::String(String::new()),
        Some("boolean") => Value::Bool(false),
        Some("integer") | Some("number") => Value::from(0),
        Some("array") => Value::Array(Vec::new()),
        Some("object") => Value::Object(Map::new()),
        _ => Value::Null,
    }
}

/// Parses a token the way JavaScript's `Number(token)` does for our purposes.
fn js_number(token: &str) -> f64 {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return 0.0;
    }
    trimmed.parse::<f64>().unwrap_or(f64::NAN)
}

/// Formats a number the way `String(n)` does, without a trailing `.0`.
pub(crate) fn number_token(value: &Value) -> String {
    match value {
        Value::Number(number) => {
            if let Some(i) = number.as_i64() {
                i.to_string()
            } else if let Some(u) = number.as_u64() {
                u.to_string()
            } else if let Some(f) = number.as_f64() {
                if f.is_finite() && f.fract() == 0.0 && f >= i64::MIN as f64 && f <= i64::MAX as f64
                {
                    (f as i64).to_string()
                } else {
                    format!("{f}")
                }
            } else {
                String::new()
            }
        }
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Turns a JSON value into its FantaCode string form.
pub(crate) fn string_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => number_token(other),
    }
}

fn encode_token(raw_schema: &Value, value: &Value, base: &str) -> Result<String, Error> {
    let schema = resolve_ref(raw_schema, base);

    if let Some(constant) = schema.get("const") {
        return Ok(encode_scalar(json_type(&schema), constant));
    }
    if let Some(token) = wire_int_of(&schema, value)? {
        return Ok(token);
    }

    match json_type(&schema) {
        Some("array") => {
            let items = schema.get("items").cloned().unwrap_or(Value::Null);
            let values = value.as_array().cloned().unwrap_or_default();
            let mut parts = Vec::with_capacity(values.len());
            for item in &values {
                parts.push(encode_token(&items, item, base)?);
            }
            Ok(parts.join("&"))
        }
        Some("object") => {
            let sep = schema
                .get("x-fanta-separator")
                .and_then(Value::as_str)
                .unwrap_or("&");
            let props = schema.get("properties").and_then(Value::as_object);
            let Some(props) = props else {
                return Ok(String::new());
            };
            if let Some(bits) = wire_bits(&schema) {
                let Some(obj) = value.as_object() else {
                    return Ok("0".to_string());
                };
                let mut packed: u64 = 0;
                for (index, key) in props.keys().enumerate() {
                    let bit = bits.get(index).and_then(Value::as_u64).unwrap_or(0);
                    if obj.get(key).and_then(Value::as_bool) == Some(true) {
                        packed |= bit;
                    }
                }
                return Ok(packed.to_string());
            }
            let Some(obj) = value.as_object() else {
                return Ok(String::new());
            };
            let mut parts = Vec::with_capacity(props.len());
            for (key, sub) in props {
                let sub_value = obj
                    .get(key)
                    .cloned()
                    .unwrap_or_else(|| default_for(&resolve_ref(sub, base)));
                parts.push(encode_token(sub, &sub_value, base)?);
            }
            Ok(parts.join(sep))
        }
        kind => Ok(encode_scalar(kind, value)),
    }
}

fn encode_scalar(kind: Option<&str>, value: &Value) -> String {
    match kind {
        Some("string") => escape_fanta(value.as_str().unwrap_or("")),
        Some("boolean") => {
            if value.as_bool().unwrap_or(false) {
                "1".to_string()
            } else {
                "0".to_string()
            }
        }
        Some("integer") | Some("number") => number_token(value),
        _ => string_of(value),
    }
}

fn decode_token(raw_schema: &Value, token: &str, name: &str, base: &str) -> Result<Value, Error> {
    let schema = resolve_ref(raw_schema, base);

    if let Some(constant) = schema.get("const") {
        return Ok(constant.clone());
    }
    if let Some(value) = enum_from_wire_int(&schema, token, name)? {
        return Ok(value);
    }

    match json_type(&schema) {
        Some("array") => {
            if token.is_empty() {
                return Ok(Value::Array(Vec::new()));
            }
            let items = schema.get("items").cloned().unwrap_or(Value::Null);
            let mut values = Vec::new();
            for (index, part) in token.split('&').enumerate() {
                values.push(decode_token(
                    &items,
                    part,
                    &format!("{name}[{index}]"),
                    base,
                )?);
            }
            Ok(Value::Array(values))
        }
        Some("object") => {
            if token.is_empty() {
                if let Some(default) = schema.get("default") {
                    return Ok(default.clone());
                }
            }
            let Some(props) = schema.get("properties").and_then(Value::as_object) else {
                return Ok(Value::Object(Map::new()));
            };
            if let Some(bits) = wire_bits(&schema) {
                if token.is_empty() || !token.chars().all(|c| c.is_ascii_digit()) {
                    return Err(Error::new(format!(
                        "Invalid bitfield for field '{name}': {token:?}"
                    )));
                }
                let packed: u64 = token.parse().map_err(|_| {
                    Error::new(format!("Invalid bitfield for field '{name}': {token:?}"))
                })?;
                let mut result = Map::new();
                for (index, key) in props.keys().enumerate() {
                    let bit = bits.get(index).and_then(Value::as_u64).unwrap_or(0);
                    result.insert(key.clone(), Value::Bool(packed & bit != 0));
                }
                return Ok(Value::Object(result));
            }
            let separator = schema
                .get("x-fanta-separator")
                .and_then(Value::as_str)
                .unwrap_or("&");
            let raw = if schema.get("x-fanta-unescape-amp").and_then(Value::as_bool) == Some(true) {
                token.replace("<and>", "&")
            } else {
                token.to_string()
            };
            let parts: Vec<&str> = raw.split(separator).collect();
            let mut result = Map::new();
            for (index, (key, sub)) in props.iter().enumerate() {
                let part = parts.get(index).copied();
                let default = resolve_ref(sub, base).get("default").cloned();
                let value = match (part, default) {
                    (None, Some(default)) => default,
                    (part, _) => {
                        decode_token(sub, part.unwrap_or(""), &format!("{name}.{key}"), base)?
                    }
                };
                result.insert(key.clone(), value);
            }
            Ok(Value::Object(result))
        }
        Some("integer") | Some("number") => {
            if token.is_empty() {
                if let Some(default) = schema.get("default") {
                    return Ok(default.clone());
                }
            }
            decode_scalar(json_type(&schema), token, name)
        }
        kind => decode_scalar(kind, token, name),
    }
}

fn decode_scalar(kind: Option<&str>, token: &str, name: &str) -> Result<Value, Error> {
    match kind {
        Some("string") => Ok(Value::String(unescape_fanta(token))),
        Some("boolean") => match token {
            "0" => Ok(Value::Bool(false)),
            "1" => Ok(Value::Bool(true)),
            _ => Err(Error::new(format!(
                "Invalid boolean for field '{name}': expected \"0\" or \"1\", got {token:?}"
            ))),
        },
        Some("integer") | Some("number") => {
            if token.trim().is_empty() {
                return Err(Error::new(format!(
                    "Invalid number for field '{name}': empty token"
                )));
            }
            let number: f64 = token
                .trim()
                .parse()
                .map_err(|_| Error::new(format!("Invalid number for field '{name}': {token:?}")))?;
            if !number.is_finite() {
                return Err(Error::new(format!(
                    "Invalid number for field '{name}': {token:?}"
                )));
            }
            if number.fract() == 0.0 && number >= i64::MIN as f64 && number <= i64::MAX as f64 {
                Ok(Value::from(number as i64))
            } else {
                Ok(Value::from(number))
            }
        }
        _ => Ok(Value::String(token.to_string())),
    }
}

/// Walks a packet schema and emits the ordered positional args list.
pub fn to_fanta_args(schema: &Value, packet: &Map<String, Value>) -> Result<Vec<String>, Error> {
    if let Some(name) = schema.get("x-fanta-codec").and_then(Value::as_str) {
        return codec(name)?.encode_fanta(packet);
    }

    let base = schema.get("$id").and_then(Value::as_str).unwrap_or("");
    let Some(props) = schema.get("properties").and_then(Value::as_object) else {
        return Ok(Vec::new());
    };

    let mut args = Vec::new();
    for (name, sub) in props {
        if name == "$header" || sub.get("x-fanta-suffix-of").is_some() {
            continue;
        }

        if json_type(sub) == Some("array") {
            let items = sub.get("items").cloned().unwrap_or(Value::Null);
            let values = packet
                .get(name)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            for item in &values {
                args.push(encode_token(&items, item, base)?);
            }
            continue;
        }

        let value = packet
            .get(name)
            .cloned()
            .unwrap_or_else(|| default_for(&resolve_ref(sub, base)));

        if let Some((suffix_name, suffix_sub)) = suffix_of(props, name) {
            let base_token = encode_token(sub, &value, base)?;
            let base_default = resolve_ref(sub, base).get("default").cloned();
            let suffix_resolved = resolve_ref(suffix_sub, base);
            let suffix_value = packet
                .get(suffix_name)
                .cloned()
                .unwrap_or_else(|| default_for(&suffix_resolved));
            let suffix_default = suffix_resolved.get("default").cloned();
            let differs = |candidate: &Value, default: Option<&Value>| default != Some(candidate);
            if differs(&value, base_default.as_ref())
                && differs(&suffix_value, suffix_default.as_ref())
            {
                let suffix_token = match wire_int_of(&suffix_resolved, &suffix_value) {
                    Ok(Some(token)) => token,
                    _ => number_token(&suffix_value),
                };
                args.push(format!("{base_token}^{suffix_token}"));
            } else {
                args.push(base_token);
            }
            continue;
        }

        args.push(encode_token(sub, &value, base)?);
    }
    Ok(args)
}

/// Walks a packet schema and parses the ordered positional args list.
pub fn from_fanta_args(schema: &Value, args: &[String]) -> Result<Map<String, Value>, Error> {
    if let Some(name) = schema.get("x-fanta-codec").and_then(Value::as_str) {
        return codec(name)?.decode_fanta(args);
    }

    let base = schema.get("$id").and_then(Value::as_str).unwrap_or("");
    let Some(props) = schema.get("properties").and_then(Value::as_object) else {
        return Ok(Map::new());
    };

    let mut result = Map::new();
    let mut cursor = 0usize;

    for (name, sub) in props {
        if name == "$header" || sub.get("x-fanta-suffix-of").is_some() {
            continue;
        }

        if json_type(sub) == Some("array") {
            let items = sub.get("items").cloned().unwrap_or(Value::Null);
            let mut values = Vec::new();
            for (index, token) in args.iter().skip(cursor).enumerate() {
                values.push(decode_token(
                    &items,
                    token,
                    &format!("{name}[{index}]"),
                    base,
                )?);
            }
            cursor = args.len();
            result.insert(name.clone(), Value::Array(values));
            continue;
        }

        let Some(token) = args.get(cursor).cloned() else {
            continue;
        };
        cursor += 1;

        if let Some((suffix_name, suffix_sub)) = suffix_of(props, name) {
            match token.split_once('^') {
                Some((base_token, suffix_token)) => {
                    result.insert(name.clone(), decode_token(sub, base_token, name, base)?);
                    if let Ok(value) = decode_token(suffix_sub, suffix_token, suffix_name, base) {
                        result.insert(suffix_name.clone(), value);
                    }
                }
                None => {
                    result.insert(name.clone(), decode_token(sub, &token, name, base)?);
                }
            }
            continue;
        }

        result.insert(name.clone(), decode_token(sub, &token, name, base)?);
    }

    Ok(result)
}
