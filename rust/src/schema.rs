//! Embedded schema registry, `$ref` resolution, defaults, validation, and
//! schema-ordered JSON output.
//!
//! The validator implements the draft-07 subset the spec actually uses:
//! `type` (including type arrays), `enum`, `const`, `required`, `properties`,
//! `additionalProperties: false`, `items`, `minLength`, `minimum`, `maximum`,
//! `if`/`then`/`else`, and `$ref` with sibling-keyword override. Unknown
//! keywords (including the project's `x-*` extensions) are ignored. Defaults
//! are applied before validation, matching the Ajv `useDefaults` setup the
//! other bindings use.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

use serde_json::{Map, Value};

use crate::error::Error;

/// One schema embedded from `spec/`.
#[derive(Debug, Clone, Copy)]
pub struct SchemaResource {
    /// The schema's absolute-path `$id` (e.g. `/types/Side.schema.json`).
    pub id: &'static str,
    /// The schema document as JSON text.
    pub json: &'static str,
}

static BUILTIN: OnceLock<HashMap<&'static str, Value>> = OnceLock::new();

fn builtin() -> &'static HashMap<&'static str, Value> {
    BUILTIN.get_or_init(|| {
        let mut map = HashMap::new();
        for resource in crate::generated::schemas::SCHEMAS {
            let schema: Value = serde_json::from_str(resource.json)
                .unwrap_or_else(|e| panic!("embedded schema {}: {e}", resource.id));
            map.insert(resource.id, schema);
        }
        map
    })
}

static CUSTOM: OnceLock<RwLock<HashMap<String, Value>>> = OnceLock::new();

fn custom() -> &'static RwLock<HashMap<String, Value>> {
    CUSTOM.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Registers a caller schema (a custom packet) under its `$id`.
pub fn register_custom_schema(id: impl Into<String>, schema: Value) {
    if let Ok(mut map) = custom().write() {
        map.insert(id.into(), schema);
    }
}

/// Removes a previously registered caller schema.
pub fn unregister_custom_schema(id: &str) {
    if let Ok(mut map) = custom().write() {
        map.remove(id);
    }
}

/// Looks up a schema by `$id`.
pub fn schema(id: &str) -> Option<Value> {
    if let Some(schema) = builtin().get(id) {
        return Some(schema.clone());
    }
    custom().read().ok()?.get(id).cloned()
}

/// Requires a schema by `$id`.
pub fn require_schema(id: &str) -> Result<Value, Error> {
    schema(id).ok_or_else(|| Error::new(format!("aolib: no schema registered as '{id}'")))
}

/// Resolves an RFC 3986-style relative `$ref` against a schema `$id`.
///
/// Schemas use absolute-path `$id`s (`/packets/schemas/MS.schema.json`) and
/// relative refs (`../../types/Side.schema.json`); resolution yields the
/// target's absolute path, which is also its `$id`.
pub fn resolve_path(reference: &str, base: &str) -> String {
    if reference.starts_with('/') {
        return reference.to_string();
    }
    if base.is_empty() {
        return reference.to_string();
    }
    let base_dir = match base.rfind('/') {
        Some(i) => &base[..=i],
        None => "",
    };
    let joined = format!("{base_dir}{reference}");
    let mut parts: Vec<&str> = Vec::new();
    for segment in joined.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    let prefix = if base.starts_with('/') { "/" } else { "" };
    format!("{prefix}{}", parts.join("/"))
}

/// Resolves a `$ref` and merges sibling keywords over the target.
pub fn resolve_ref(schema: &Value, base: &str) -> Value {
    let Some(reference) = schema.get("$ref").and_then(Value::as_str) else {
        return schema.clone();
    };
    let id = resolve_path(reference, base);
    let Some(target) = self::schema(&id) else {
        return schema.clone();
    };
    let mut merged = target;
    if let (Some(dst), Some(src)) = (merged.as_object_mut(), schema.as_object()) {
        for (key, value) in src {
            if key != "$ref" {
                dst.insert(key.clone(), value.clone());
            }
        }
    }
    merged
}

fn schema_base(schema: &Value, fallback: &str) -> String {
    schema
        .get("$id")
        .and_then(Value::as_str)
        .unwrap_or(fallback)
        .to_string()
}

/// Checks that every `$ref` reachable from `schema` resolves.
pub fn check_schema(schema: &Value) -> Result<(), Error> {
    let mut seen = std::collections::HashSet::new();
    check_at(schema, schema_base(schema, ""), &mut seen)
}

fn check_at(
    schema: &Value,
    base: String,
    seen: &mut std::collections::HashSet<String>,
) -> Result<(), Error> {
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        let id = resolve_path(reference, &base);
        if !seen.insert(id.clone()) {
            return Ok(());
        }
        let target = self::schema(&id).ok_or_else(|| {
            Error::new(format!(
                "aolib: $ref '{reference}' does not resolve (want {id})"
            ))
        })?;
        return check_at(&target, schema_base(&target, &id), seen);
    }
    if let Some(props) = schema.get("properties").and_then(Value::as_object) {
        for sub in props.values() {
            check_at(sub, base.clone(), seen)?;
        }
    }
    if let Some(items) = schema.get("items") {
        check_at(items, base.clone(), seen)?;
    }
    for keyword in ["if", "then", "else"] {
        if let Some(sub) = schema.get(keyword) {
            check_at(sub, base.clone(), seen)?;
        }
    }
    Ok(())
}

/// Fills `default` values for missing properties, recursively.
pub fn apply_defaults(schema: &Value, value: &mut Value, base: &str) {
    let resolved = resolve_ref(schema, base);
    let base = schema_base(&resolved, base);
    let Some(props) = resolved.get("properties").and_then(Value::as_object) else {
        return;
    };
    let Some(obj) = value.as_object_mut() else {
        return;
    };
    for (key, sub) in props {
        if let Some(slot) = obj.get_mut(key) {
            apply_defaults_value(sub, slot, &base);
        } else if let Some(default) = sub.get("default") {
            obj.insert(key.clone(), default.clone());
        }
    }
}

fn apply_defaults_value(schema: &Value, value: &mut Value, base: &str) {
    let resolved = resolve_ref(schema, base);
    let base = schema_base(&resolved, base);
    match resolved.get("type").and_then(Value::as_str) {
        Some("object") => apply_defaults(&resolved, value, &base),
        Some("array") => {
            if let (Some(items), Some(array)) = (resolved.get("items"), value.as_array_mut()) {
                for item in array {
                    apply_defaults_value(items, item, &base);
                }
            }
        }
        _ => {}
    }
}

/// Validates `value` against `schema` (a draft-07 subset; see module docs).
pub fn validate_value(schema: &Value, value: &Value) -> Result<(), Error> {
    let mut issues = Vec::new();
    validate_at(schema, value, "", &schema_base(schema, ""), &mut issues);
    if issues.is_empty() {
        return Ok(());
    }
    let title = schema
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("<packet>");
    Err(Error::new(format!(
        "Validation failed for {title}: {}",
        issues.join("; ")
    )))
}

fn validate_at(raw: &Value, value: &Value, path: &str, base: &str, issues: &mut Vec<String>) {
    let schema = resolve_ref(raw, base);
    let base = schema_base(&schema, base);
    let at = if path.is_empty() {
        "/".to_string()
    } else {
        path.to_string()
    };

    if let Some(expected) = schema.get("type") {
        if !matches_type(expected, value) {
            issues.push(format!("{at} must be of type {}", type_label(expected)));
            return;
        }
    }

    if let Some(expected) = schema.get("const") {
        if value != expected {
            issues.push(format!("{at} must be {expected}"));
        }
    }
    if let Some(values) = schema.get("enum").and_then(Value::as_array) {
        if !values.contains(value) {
            issues.push(format!("{at} must be one of the enum values"));
        }
    }
    if let Some(min) = schema.get("minLength").and_then(Value::as_u64) {
        if let Some(text) = value.as_str() {
            if (text.chars().count() as u64) < min {
                issues.push(format!("{at} must be at least {min} characters long"));
            }
        }
    }
    if let Some(min) = schema.get("minimum").and_then(Value::as_f64) {
        if value.as_f64().is_some_and(|v| v < min) {
            issues.push(format!("{at} must be >= {min}"));
        }
    }
    if let Some(max) = schema.get("maximum").and_then(Value::as_f64) {
        if value.as_f64().is_some_and(|v| v > max) {
            issues.push(format!("{at} must be <= {max}"));
        }
    }

    if let Some(obj) = value.as_object() {
        if let Some(required) = schema.get("required").and_then(Value::as_array) {
            for key in required.iter().filter_map(Value::as_str) {
                if !obj.contains_key(key) {
                    issues.push(format!("{} is required", child_path(path, key)));
                }
            }
        }
        if let Some(props) = schema.get("properties").and_then(Value::as_object) {
            for (key, sub) in props {
                if let Some(sub_value) = obj.get(key) {
                    validate_at(sub, sub_value, &child_path(path, key), &base, issues);
                }
            }
        }
        if schema.get("additionalProperties").and_then(Value::as_bool) == Some(false) {
            let props = schema.get("properties").and_then(Value::as_object);
            for key in obj.keys() {
                if !props.is_some_and(|p| p.contains_key(key)) {
                    issues.push(format!("{} is not allowed", child_path(path, key)));
                }
            }
        }
    }

    if let (Some(array), Some(items)) = (value.as_array(), schema.get("items")) {
        for (index, item) in array.iter().enumerate() {
            validate_at(
                items,
                item,
                &child_path(path, &index.to_string()),
                &base,
                issues,
            );
        }
    }

    if let Some(if_schema) = schema.get("if") {
        let mut probe = Vec::new();
        validate_at(if_schema, value, path, &base, &mut probe);
        if probe.is_empty() {
            if let Some(then_schema) = schema.get("then") {
                validate_at(then_schema, value, path, &base, issues);
            }
        } else if let Some(else_schema) = schema.get("else") {
            validate_at(else_schema, value, path, &base, issues);
        }
    }
}

fn child_path(path: &str, key: &str) -> String {
    format!("{}/{}", path.trim_end_matches('/'), key)
}

fn matches_type(expected: &Value, value: &Value) -> bool {
    match expected {
        Value::String(kind) => type_matches(kind, value),
        Value::Array(list) => list
            .iter()
            .filter_map(Value::as_str)
            .any(|kind| type_matches(kind, value)),
        _ => true,
    }
}

fn type_matches(kind: &str, value: &Value) -> bool {
    match kind {
        "string" => value.is_string(),
        "integer" => {
            value.as_i64().is_some()
                || value.as_u64().is_some()
                || value
                    .as_f64()
                    .is_some_and(|f| f.is_finite() && f.fract() == 0.0)
        }
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        "null" => value.is_null(),
        _ => true,
    }
}

fn type_label(expected: &Value) -> String {
    match expected {
        Value::String(kind) => kind.clone(),
        Value::Array(list) => list
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("|"),
        _ => "value".to_string(),
    }
}

/// Builds the JSON envelope in spec key order: `$header`, schema properties in
/// schema order (nested objects too), then `$extras` sorted by key.
pub fn order_json(
    schema: &Value,
    envelope: &Value,
    extras: Option<&Map<String, Value>>,
) -> Result<Value, Error> {
    let base = schema_base(schema, "");
    let mut out = Map::new();
    if let Some(obj) = envelope.as_object() {
        if let Some(props) = schema.get("properties").and_then(Value::as_object) {
            for (key, sub) in props {
                if let Some(value) = obj.get(key) {
                    out.insert(key.clone(), order_value(sub, value, &base));
                }
            }
        }
    }

    if let Some(extras) = extras {
        let mut keys: Vec<&String> = extras.keys().collect();
        keys.sort();
        let props = schema.get("properties").and_then(Value::as_object);
        for key in keys {
            if props.is_some_and(|p| p.contains_key(key)) || key.starts_with('$') {
                return Err(Error::new(format!(
                    "encode: $extras key '{key}' collides with a schema field or reserved name"
                )));
            }
            out.insert(key.clone(), extras[key].clone());
        }
    }

    Ok(Value::Object(out))
}

fn order_value(raw_schema: &Value, value: &Value, base: &str) -> Value {
    let schema = resolve_ref(raw_schema, base);
    let base = schema_base(&schema, base);
    if let Some(array) = value.as_array() {
        let items = schema.get("items");
        return Value::Array(
            array
                .iter()
                .map(|item| match items {
                    Some(items) => order_value(items, item, &base),
                    None => normalize_number(item),
                })
                .collect(),
        );
    }
    if let Some(obj) = value.as_object() {
        if let Some(props) = schema.get("properties").and_then(Value::as_object) {
            let mut out = Map::new();
            for (key, sub) in props {
                if let Some(sub_value) = obj.get(key) {
                    out.insert(key.clone(), order_value(sub, sub_value, &base));
                }
            }
            return Value::Object(out);
        }
    }
    normalize_number(value)
}

/// Integral floats print as integers, matching `JSON.stringify(5.0)` / Ajv.
fn normalize_number(value: &Value) -> Value {
    if let Some(f) = value.as_f64() {
        if f.is_finite() && f.fract() == 0.0 && f >= i64::MIN as f64 && f <= i64::MAX as f64 {
            return Value::from(f as i64);
        }
    }
    value.clone()
}
