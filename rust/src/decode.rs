//! Decode: wire string -> typed packet or JSON object.
//!
//! Auto-detects the format from the first byte (`{` => JSON envelope,
//! anything else => FantaCode), parses into a partial object, then validates
//! and fills defaults from the schema. Extras (JSON only) are collected into
//! `$extras`; const padding other than `$header` is stripped.

use serde_json::{Map, Value};

use crate::error::Error;
use crate::fanta;
use crate::schema;
use crate::wire::strip_fanta_terminator;

/// Decodes `wire` against the spec schema identified by `schema_id`.
pub fn decode_value(schema_id: &str, wire: &str) -> Result<Value, Error> {
    let schema = schema::require_schema(schema_id)?;
    decode_with_schema(&schema, wire)
}

/// Decodes `wire` against `schema`.
pub fn decode_with_schema(schema: &Value, wire: &str) -> Result<Value, Error> {
    if wire.starts_with('{') {
        decode_json(schema, wire)
    } else {
        decode_fanta(schema, wire)
    }
}

/// Reads the header from a wire frame without decoding the body.
pub fn read_header(wire: &str) -> Result<String, Error> {
    if wire.starts_with('{') {
        let parsed: Value = serde_json::from_str(wire)
            .map_err(|err| Error::new(format!("Invalid JSON wire: {err}")))?;
        parsed
            .get("$header")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| Error::new("JSON envelope missing $header string"))
    } else {
        Ok(wire.split('#').next().unwrap_or(wire).to_string())
    }
}

fn decode_json(schema: &Value, wire: &str) -> Result<Value, Error> {
    let parsed: Value = serde_json::from_str(wire)
        .map_err(|err| Error::new(format!("Invalid JSON wire: {err}")))?;
    let object = parsed
        .as_object()
        .ok_or_else(|| Error::new("decode: JSON envelope must be an object"))?;

    let expected = header_of(schema)?;
    match object.get("$header").and_then(Value::as_str) {
        Some(actual) if actual == expected => {}
        other => {
            return Err(Error::new(format!(
                "Wire header mismatch: expected '{expected}', got '{}'",
                other.unwrap_or("<missing>")
            )))
        }
    }

    let props = schema.get("properties").and_then(Value::as_object);
    let mut fields = Map::new();
    let mut extras = Map::new();
    for (key, value) in object {
        if props.is_some_and(|props| props.contains_key(key)) {
            fields.insert(key.clone(), value.clone());
        } else {
            extras.insert(key.clone(), value.clone());
        }
    }

    let base = schema.get("$id").and_then(Value::as_str).unwrap_or("");
    let mut fields = Value::Object(fields);
    schema::apply_defaults(schema, &mut fields, base);
    schema::validate_value(schema, &fields)?;
    strip_consts(schema, &mut fields);
    if !extras.is_empty() {
        if let Some(object) = fields.as_object_mut() {
            object.insert("$extras".to_string(), Value::Object(extras));
        }
    }
    Ok(fields)
}

fn decode_fanta(schema: &Value, wire: &str) -> Result<Value, Error> {
    let trimmed = strip_fanta_terminator(wire);
    let mut parts = trimmed.split('#');
    let actual = parts.next().unwrap_or("");
    let expected = header_of(schema)?;
    if actual != expected {
        return Err(Error::new(format!(
            "Wire header mismatch: expected '{expected}', got '{actual}'"
        )));
    }
    let args: Vec<String> = parts.map(str::to_string).collect();
    let partial = fanta::from_fanta_args(schema, &args)?;

    let mut result = Map::new();
    result.insert("$header".to_string(), Value::String(expected));
    for (key, value) in partial {
        result.insert(key, value);
    }

    let base = schema.get("$id").and_then(Value::as_str).unwrap_or("");
    let mut result = Value::Object(result);
    schema::apply_defaults(schema, &mut result, base);
    schema::validate_value(schema, &result)?;
    strip_consts(schema, &mut result);
    Ok(result)
}

fn strip_consts(schema: &Value, value: &mut Value) {
    let Some(props) = schema.get("properties").and_then(Value::as_object) else {
        return;
    };
    let Some(object) = value.as_object_mut() else {
        return;
    };
    for (key, sub) in props {
        if key != "$header" && sub.get("const").is_some() {
            object.remove(key);
        }
    }
}

fn header_of(schema: &Value) -> Result<String, Error> {
    schema
        .get("properties")
        .and_then(|props| props.get("$header"))
        .and_then(|header| header.get("const"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| Error::new("decode: schema is missing a string `$header` const"))
}
