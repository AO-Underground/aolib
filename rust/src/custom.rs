//! Custom packets: headers the spec doesn't define.
//!
//! With a schema they get the spec packets' JSON, FantaCode, validation and
//! defaults; without one they are JSON-only (the payload's own fields after
//! `$header`). The optional `fanta`/`json` forms override either encoding.
//!
//! Spec headers are reserved: add fields to those with `$extras` instead.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

use serde_json::{Map, Value};

use crate::error::Error;
use crate::schema;
use crate::wire::{frame_fanta, WireMode};
use crate::{decode, encode, packets};

/// A caller-supplied FantaCode encoder.
pub type FantaEncode = Box<dyn Fn(&Map<String, Value>) -> Result<Vec<String>, Error> + Send + Sync>;
/// A caller-supplied FantaCode decoder.
pub type FantaDecode = Box<dyn Fn(&[String]) -> Result<Map<String, Value>, Error> + Send + Sync>;
/// A caller-supplied JSON encoder.
pub type JsonEncode = Box<dyn Fn(&Map<String, Value>) -> Result<String, Error> + Send + Sync>;
/// A caller-supplied JSON decoder.
pub type JsonDecode = Box<dyn Fn(&str) -> Result<Map<String, Value>, Error> + Send + Sync>;

/// A caller-supplied FantaCode form.
pub struct FantaForm {
    /// Encodes the packet fields (no `$header`) to positional args.
    pub encode: FantaEncode,
    /// Decodes positional args back to the packet fields.
    pub decode: FantaDecode,
}

/// A caller-supplied JSON envelope form.
pub struct JsonForm {
    /// Encodes the packet fields (no `$header`) to a JSON object string.
    pub encode: JsonEncode,
    /// Decodes a JSON object string back to the packet fields.
    pub decode: JsonDecode,
}

/// Options for [`register_packet`].
#[derive(Default)]
pub struct PacketOptions {
    /// A schema in the spec's packet format; it may `$ref` the shared types.
    pub schema: Option<Value>,
    /// A FantaCode override for wire shapes the walker rules don't cover.
    pub fanta: Option<FantaForm>,
    /// A JSON override for envelopes that aren't 1:1 with the schema.
    pub json: Option<JsonForm>,
}

impl PacketOptions {
    /// A schema-driven custom packet (validation, defaults, both wire forms).
    pub fn schema(schema: Value) -> Self {
        Self {
            schema: Some(schema),
            ..Self::default()
        }
    }

    /// A JSON-only custom packet: no schema, no FantaCode form.
    pub fn json_only() -> Self {
        Self::default()
    }
}

struct CustomPacket {
    schema: Option<Value>,
    fanta: Option<FantaForm>,
    json: Option<JsonForm>,
}

static REGISTRY: OnceLock<RwLock<HashMap<String, Arc<CustomPacket>>>> = OnceLock::new();

fn registry() -> &'static RwLock<HashMap<String, Arc<CustomPacket>>> {
    REGISTRY.get_or_init(|| RwLock::new(HashMap::new()))
}

/// True when `header` belongs to a spec packet.
pub fn is_spec_header(header: &str) -> bool {
    packets::c2s_schema_id(header).is_some() || packets::s2c_schema_id(header).is_some()
}

fn lookup(header: &str) -> Result<Option<Arc<CustomPacket>>, Error> {
    registry()
        .read()
        .map_err(|_| Error::new("aolib: custom packet registry is poisoned"))
        .map(|registry| registry.get(header).cloned())
}

fn schema_id(header: &str) -> String {
    format!("/packets/schemas/{header}.schema.json")
}

/// Registers a header the spec doesn't define. Replaces any earlier
/// registration for the same header.
pub fn register_packet(header: &str, options: PacketOptions) -> Result<(), Error> {
    if header.trim().is_empty() {
        return Err(Error::new(
            "aolib: register_packet requires a non-empty header",
        ));
    }
    if is_spec_header(header) {
        return Err(Error::new(format!(
            "aolib: '{header}' is a spec packet; add fields to it with $extras"
        )));
    }

    let PacketOptions {
        schema,
        fanta,
        json,
    } = options;
    let schema = match schema {
        Some(schema) => {
            if let Some(declared) = schema
                .get("properties")
                .and_then(|props| props.get("$header"))
                .and_then(|value| value.get("const"))
                .and_then(Value::as_str)
            {
                if declared != header {
                    return Err(Error::new(format!(
                        "aolib: schema for '{header}' declares $header {declared:?}"
                    )));
                }
            }

            let id = schema_id(header);
            let mut object = Map::new();
            object.insert("$id".to_string(), Value::String(id.clone()));
            object.insert("title".to_string(), Value::String(header.to_string()));
            if let Some(existing) = schema.as_object() {
                for (key, value) in existing {
                    if key != "properties" {
                        object.insert(key.clone(), value.clone());
                    }
                }
            }
            let mut props = Map::new();
            props.insert(
                "$header".to_string(),
                serde_json::json!({ "type": "string", "const": header }),
            );
            if let Some(existing) = schema.get("properties").and_then(Value::as_object) {
                for (key, value) in existing {
                    props.insert(key.clone(), value.clone());
                }
            }
            object.insert("properties".to_string(), Value::Object(props));

            let schema = Value::Object(object);
            schema::check_schema(&schema)?;
            schema::register_custom_schema(id, schema.clone());
            Some(schema)
        }
        None => None,
    };

    registry()
        .write()
        .map_err(|_| Error::new("aolib: custom packet registry is poisoned"))?
        .insert(
            header.to_string(),
            Arc::new(CustomPacket {
                schema,
                fanta,
                json,
            }),
        );
    Ok(())
}

/// Removes a custom packet (and its schema) from the global registry.
pub fn unregister_packet(header: &str) {
    if let Ok(mut registry) = registry().write() {
        registry.remove(header);
    }
    schema::unregister_custom_schema(&schema_id(header));
}

/// Encodes a registered custom packet; errors if it has no form for `mode`.
pub fn encode_custom(packet: &Value, mode: WireMode) -> Result<String, Error> {
    let header = packet
        .get("$header")
        .and_then(Value::as_str)
        .filter(|header| !header.is_empty())
        .ok_or_else(|| Error::new("aolib: send_custom requires a non-empty string $header"))?;
    let custom = lookup(header)?.ok_or_else(|| {
        Error::new(format!(
            "aolib: '{header}' is not registered; call register_packet first"
        ))
    })?;

    let mut fields = packet
        .as_object()
        .cloned()
        .ok_or_else(|| Error::new("encode: custom packet must be a JSON object"))?;
    fields.remove("$header");

    if let Some(schema) = &custom.schema {
        validate_fields(schema, header, &fields)?;
    }

    if mode == WireMode::Json {
        if let Some(form) = &custom.json {
            let encoded = (form.encode)(&fields)?;
            let mut parsed: Map<String, Value> = serde_json::from_str::<Value>(&encoded)?
                .as_object()
                .cloned()
                .ok_or_else(|| Error::new("encode: custom JSON form must return an object"))?;
            parsed.remove("$header");
            let mut out = Map::new();
            out.insert("$header".to_string(), Value::String(header.to_string()));
            for (key, value) in parsed {
                out.insert(key, value);
            }
            return serde_json::to_string(&Value::Object(out)).map_err(Into::into);
        }
    }
    if mode == WireMode::Fanta {
        if let Some(form) = &custom.fanta {
            let args = (form.encode)(&fields)?;
            return Ok(frame_fanta(header, &args));
        }
    }

    if let Some(schema) = &custom.schema {
        return encode::encode_with_schema(schema, packet, mode);
    }
    if mode == WireMode::Fanta {
        return Err(Error::new(format!(
            "aolib: '{header}' is JSON-only and this session is in FantaCode mode"
        )));
    }

    let mut out = Map::new();
    out.insert("$header".to_string(), Value::String(header.to_string()));
    for (key, value) in &fields {
        if key != "$extras" {
            out.insert(key.clone(), value.clone());
        }
    }
    if let Some(extras) = fields.get("$extras").and_then(Value::as_object) {
        for (key, value) in extras {
            out.insert(key.clone(), value.clone());
        }
    }
    serde_json::to_string(&Value::Object(out)).map_err(Into::into)
}

/// Decodes a frame for a registered custom packet; `Ok(None)` when the header
/// isn't registered or has no form for the frame's format.
pub fn decode_custom(header: &str, wire: &str) -> Result<Option<Value>, Error> {
    let Some(custom) = lookup(header)? else {
        return Ok(None);
    };
    let json = wire.starts_with('{');
    let mut packet: Map<String, Value>;

    if let Some(form) = custom.json.as_ref().filter(|_| json) {
        packet = (form.decode)(wire)?;
        packet.insert("$header".to_string(), Value::String(header.to_string()));
    } else if let Some(form) = custom.fanta.as_ref().filter(|_| !json) {
        let args = custom_fanta_args(header, wire);
        packet = (form.decode)(&args)?;
        packet.insert("$header".to_string(), Value::String(header.to_string()));
    } else if let Some(schema) = &custom.schema {
        return decode::decode_with_schema(schema, wire).map(Some);
    } else if json {
        return serde_json::from_str(wire).map(Some).map_err(Into::into);
    } else {
        return Ok(None);
    }

    if let Some(schema) = &custom.schema {
        let mut value = Value::Object(packet);
        let base = schema.get("$id").and_then(Value::as_str).unwrap_or("");
        schema::apply_defaults(schema, &mut value, base);
        schema::validate_value(schema, &value)?;
        packet = value
            .as_object()
            .cloned()
            .ok_or_else(|| Error::new("decode: custom packet must be an object"))?;
    }
    Ok(Some(Value::Object(packet)))
}

fn custom_fanta_args(header: &str, wire: &str) -> Vec<String> {
    let trimmed = match wire.strip_suffix('%') {
        Some(rest) => rest.strip_suffix('#').unwrap_or(rest),
        None => wire,
    };
    let rest = trimmed
        .strip_prefix(header)
        .and_then(|rest| rest.strip_prefix('#'))
        .unwrap_or("");
    if rest.is_empty() {
        Vec::new()
    } else {
        rest.split('#').map(str::to_string).collect()
    }
}

fn validate_fields(schema: &Value, header: &str, fields: &Map<String, Value>) -> Result<(), Error> {
    let mut envelope = fields.clone();
    envelope.insert("$header".to_string(), Value::String(header.to_string()));
    let mut value = Value::Object(envelope);
    let base = schema.get("$id").and_then(Value::as_str).unwrap_or("");
    schema::apply_defaults(schema, &mut value, base);
    schema::validate_value(schema, &value)
}
