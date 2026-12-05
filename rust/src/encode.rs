//! Encode: typed packet or JSON object -> wire string.
//!
//! Validation is schema-driven: defaults fill in, required-field misses error.
//! `$extras` bypasses validation and is JSON-only. The library owns the two
//! wire-format steps a validator can't express: the JSON envelope order and
//! the positional FantaCode walk.

use serde_json::{Map, Value};

use crate::error::Error;
use crate::fanta;
use crate::schema;
use crate::wire::{frame_fanta, WireMode};

/// Encodes `packet` against the spec schema identified by `schema_id`.
pub fn encode_value(schema_id: &str, packet: &Value, mode: WireMode) -> Result<String, Error> {
    let schema = schema::require_schema(schema_id)?;
    encode_with_schema(&schema, packet, mode)
}

/// Encodes `packet` against `schema`.
pub fn encode_with_schema(schema: &Value, packet: &Value, mode: WireMode) -> Result<String, Error> {
    let header = header_of(schema)?;
    let object = packet
        .as_object()
        .ok_or_else(|| Error::new("encode: packet must be a JSON object"))?;
    if let Some(actual) = object.get("$header").and_then(Value::as_str) {
        if actual != header {
            return Err(Error::new(format!(
                "encode: wire header mismatch: expected '{header}', got '{actual}'"
            )));
        }
    }
    let extras = match object.get("$extras") {
        None => None,
        Some(Value::Object(map)) => Some(map.clone()),
        Some(_) => return Err(Error::new("encode: $extras must be an object")),
    };

    let mut envelope = Map::new();
    envelope.insert("$header".to_string(), Value::String(header.to_string()));
    for (key, value) in object {
        if key != "$header" && key != "$extras" {
            envelope.insert(key.clone(), value.clone());
        }
    }

    let base = schema.get("$id").and_then(Value::as_str).unwrap_or("");
    let mut envelope = Value::Object(envelope);
    schema::apply_defaults(schema, &mut envelope, base);
    schema::validate_value(schema, &envelope)?;

    match mode {
        WireMode::Fanta => {
            let object = envelope
                .as_object()
                .ok_or_else(|| Error::new("encode: packet must be a JSON object"))?;
            let args = fanta::to_fanta_args(schema, object)?;
            Ok(frame_fanta(&header, &args))
        }
        WireMode::Json => {
            let ordered = schema::order_json(schema, &envelope, extras.as_ref())?;
            serde_json::to_string(&ordered).map_err(Into::into)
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
        .ok_or_else(|| Error::new("encode: schema is missing a string `$header` const"))
}
