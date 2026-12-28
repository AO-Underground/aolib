//! Render JSON Schema values as Rust types and literals.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use crate::load::{EnumDef, TypeDef};

/// One synthesized struct for an inline object (e.g. `SC.char_data` items).
#[derive(Clone)]
pub struct Inline {
    pub name: String,
    pub schema: Value,
}

/// A rendered struct field, with its `Default` expression.
pub struct FieldDef {
    pub key: String,
    pub ident: String,
    pub ty: String,
    pub default: String,
    /// The packet can leave the field out.
    pub optional: bool,
    pub doc: Option<String>,
}

/// Turns schema fragments into Rust types/literals while recording imports.
pub struct Renderer<'a> {
    pub enums: &'a BTreeMap<String, EnumDef>,
    pub types: &'a BTreeMap<String, TypeDef>,
    pub schemas: &'a BTreeMap<String, Value>,
    pub used_enums: BTreeSet<String>,
    pub used_types: BTreeSet<String>,
    pub inline: Vec<Inline>,
    inline_by_name: BTreeMap<String, Value>,
}

impl<'a> Renderer<'a> {
    pub fn new(
        enums: &'a BTreeMap<String, EnumDef>,
        types: &'a BTreeMap<String, TypeDef>,
        schemas: &'a BTreeMap<String, Value>,
    ) -> Self {
        Self {
            enums,
            types,
            schemas,
            used_enums: BTreeSet::new(),
            used_types: BTreeSet::new(),
            inline: Vec::new(),
            inline_by_name: BTreeMap::new(),
        }
    }

    /// Renders every non-header, non-const property of `schema`.
    pub fn struct_fields(&mut self, schema: &Value, struct_hint: &str) -> Vec<FieldDef> {
        let mut fields = Vec::new();
        let Some(props) = schema.get("properties").and_then(Value::as_object) else {
            return fields;
        };
        for (key, sub) in props {
            if key == "$header" || sub.get("const").is_some() {
                continue;
            }
            let hint = format!("{struct_hint}{}", pascal(key));
            let ty = self.field_type(sub, &hint);
            fields.push(FieldDef {
                key: key.clone(),
                ident: field_ident(key),
                ty,
                default: self.default_expr(sub),
                optional: false,
                doc: description(sub),
            });
        }
        fields
    }

    /// The fields of a packet, where a property that is neither required nor
    /// defaulted is an `Option`.
    pub fn packet_fields(&mut self, schema: &Value, struct_hint: &str) -> Vec<FieldDef> {
        let mut fields = self.struct_fields(schema, struct_hint);
        let required = schema.get("required").and_then(Value::as_array);
        for field in &mut fields {
            let is_required =
                required.is_some_and(|names| names.iter().any(|name| *name == field.key));
            if !is_required && schema["properties"][&field.key].get("default").is_none() {
                field.ty = format!("Option<{}>", field.ty);
                field.default = "None".to_string();
                field.optional = true;
            }
        }
        fields
    }

    /// The Rust type for one property schema.
    pub fn field_type(&mut self, sub: &Value, hint: &str) -> String {
        if let Some(name) = self.enum_name(sub) {
            self.used_enums.insert(name.clone());
            return name;
        }
        if let Some(name) = self.shared_type_name(sub) {
            self.used_types.insert(name.clone());
            return name;
        }

        let resolved = self.resolve(sub);
        match resolved.get("type") {
            Some(Value::String(t)) => match t.as_str() {
                "string" => "String".to_string(),
                "integer" => "i64".to_string(),
                "number" => "f64".to_string(),
                "boolean" => "bool".to_string(),
                "array" => {
                    let items = resolved
                        .get("items")
                        .cloned()
                        .unwrap_or(Value::Object(Map::new()));
                    format!("Vec<{}>", self.field_type(&items, hint))
                }
                "object" => {
                    if resolved
                        .get("properties")
                        .and_then(Value::as_object)
                        .is_some()
                    {
                        self.inline_struct(hint, &resolved)
                    } else {
                        "serde_json::Map<String, serde_json::Value>".to_string()
                    }
                }
                _ => "serde_json::Value".to_string(),
            },
            Some(Value::Array(_)) => "serde_json::Value".to_string(),
            _ => {
                if resolved
                    .get("properties")
                    .and_then(Value::as_object)
                    .is_some()
                {
                    self.inline_struct(hint, &resolved)
                } else {
                    "serde_json::Value".to_string()
                }
            }
        }
    }

    fn inline_struct(&mut self, hint: &str, schema: &Value) -> String {
        if let Some(existing) = self.inline_by_name.get(hint) {
            if existing == schema {
                return hint.to_string();
            }
            let mut n = 2;
            loop {
                let candidate = format!("{hint}{n}");
                if let Some(existing) = self.inline_by_name.get(&candidate) {
                    if existing == schema {
                        return candidate;
                    }
                    n += 1;
                    continue;
                }
                self.inline_by_name
                    .insert(candidate.clone(), schema.clone());
                self.inline.push(Inline {
                    name: candidate.clone(),
                    schema: schema.clone(),
                });
                return candidate;
            }
        }
        self.inline_by_name.insert(hint.to_string(), schema.clone());
        self.inline.push(Inline {
            name: hint.to_string(),
            schema: schema.clone(),
        });
        hint.to_string()
    }

    /// The enum name a `$ref` points at, if any.
    pub fn enum_name(&self, sub: &Value) -> Option<String> {
        let reference = sub.get("$ref")?.as_str()?;
        let name = ref_basename(reference);
        self.enums.contains_key(&name).then_some(name)
    }

    /// The shared object type name a `$ref` points at, if any.
    pub fn shared_type_name(&self, sub: &Value) -> Option<String> {
        let reference = sub.get("$ref")?.as_str()?;
        let name = ref_basename(reference);
        self.types.contains_key(&name).then_some(name)
    }

    /// Resolves a `$ref` and merges sibling keywords over the target.
    pub fn resolve(&self, sub: &Value) -> Value {
        let Some(reference) = sub.get("$ref").and_then(Value::as_str) else {
            return sub.clone();
        };
        let name = ref_basename(reference);
        let target = self
            .enums
            .get(&name)
            .map(|e| &e.schema)
            .or_else(|| self.types.get(&name).map(|t| &t.schema))
            .or_else(|| self.schemas.get(reference));
        let Some(target) = target else {
            return sub.clone();
        };
        let mut merged = target.clone();
        if let (Some(dst), Some(src)) = (merged.as_object_mut(), sub.as_object()) {
            for (key, value) in src {
                if key != "$ref" {
                    dst.insert(key.clone(), value.clone());
                }
            }
        }
        merged
    }

    /// The `Default` expression for a property (schema default when present).
    pub fn default_expr(&self, sub: &Value) -> String {
        let Some(default) = sub.get("default") else {
            return "Default::default()".to_string();
        };
        if let Some(value) = default.as_str() {
            if let Some(enum_name) = self.enum_name(sub) {
                return format!("{enum_name}::{}", variant_name(value));
            }
        }
        if let (Some(type_name), Some(obj)) = (self.shared_type_name(sub), default.as_object()) {
            if let Some(target) = self.types.get(&type_name) {
                return self.object_literal(&type_name, &target.schema, obj);
            }
        }
        self.literal(default, sub)
    }

    /// Renders one JSON value as a Rust expression.
    pub fn literal(&self, value: &Value, schema: &Value) -> String {
        match value {
            Value::String(text) => {
                if let Some(enum_name) = self.enum_name(schema) {
                    return format!("{enum_name}::{}", variant_name(text));
                }
                if text.is_empty() {
                    "String::new()".to_string()
                } else {
                    format!("{text:?}.to_string()")
                }
            }
            Value::Number(number) => {
                let is_number =
                    self.resolve(schema).get("type").and_then(Value::as_str) == Some("number");
                if is_number {
                    if let Some(f) = number.as_f64() {
                        return format!("{f:?}");
                    }
                }
                if let Some(i) = number.as_i64() {
                    i.to_string()
                } else if let Some(u) = number.as_u64() {
                    u.to_string()
                } else if let Some(f) = number.as_f64() {
                    format!("{f:?}")
                } else {
                    "Default::default()".to_string()
                }
            }
            Value::Bool(flag) => flag.to_string(),
            Value::Null => "serde_json::Value::Null".to_string(),
            Value::Array(items) => {
                if items.is_empty() {
                    "Vec::new()".to_string()
                } else {
                    let item_schema = schema.get("items").cloned().unwrap_or(Value::Null);
                    let rendered = items
                        .iter()
                        .map(|item| self.literal(item, &item_schema))
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("vec![{rendered}]")
                }
            }
            Value::Object(obj) => {
                if let Some(type_name) = self.shared_type_name(schema) {
                    if let Some(target) = self.types.get(&type_name) {
                        return self.object_literal(&type_name, &target.schema, obj);
                    }
                }
                "serde_json::Value::Null".to_string()
            }
        }
    }

    fn object_literal(
        &self,
        type_name: &str,
        schema: &Value,
        value: &Map<String, Value>,
    ) -> String {
        let mut parts = Vec::new();
        if let Some(props) = schema.get("properties").and_then(Value::as_object) {
            for (key, sub) in props {
                if key == "$header" || sub.get("const").is_some() {
                    continue;
                }
                let ident = field_ident(key);
                let expr = match value.get(key) {
                    Some(v) => self.literal(v, sub),
                    None => self.default_expr(sub),
                };
                parts.push(format!("{ident}: {expr}"));
            }
        }
        format!("{type_name} {{ {} }}", parts.join(", "))
    }
}

fn ref_basename(reference: &str) -> String {
    reference
        .rsplit('/')
        .next()
        .unwrap_or(reference)
        .trim_end_matches(".schema.json")
        .to_string()
}

/// `player_count` -> `PlayerCount`, `unused_3` -> `Unused3`.
pub fn pascal(name: &str) -> String {
    let mut out = String::new();
    let mut upper = true;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            if upper {
                out.extend(ch.to_uppercase());
                upper = false;
            } else {
                out.push(ch);
            }
        } else {
            upper = true;
        }
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'V');
    }
    if out.is_empty() {
        out.push('V');
    }
    out
}

/// The Rust enum variant for a wire value.
pub fn variant_name(value: &str) -> String {
    pascal(value)
}

/// A Rust field identifier for a JSON key, keeping keywords raw.
pub fn field_ident(key: &str) -> String {
    if key.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return format!("f_{key}");
    }
    if is_rust_keyword(key) {
        format!("r#{key}")
    } else {
        key.to_string()
    }
}

fn is_rust_keyword(name: &str) -> bool {
    matches!(
        name,
        "as" | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
            | "try"
            | "async"
            | "await"
    )
}

pub fn description(schema: &Value) -> Option<String> {
    let raw = schema.get("description")?.as_str()?;
    let text = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

/// Wraps `text` in a raw string literal with enough `#`s to stay unambiguous.
pub fn raw_string(text: &str) -> String {
    let mut hashes = 1;
    loop {
        let closing = format!("\"{}", "#".repeat(hashes));
        if !text.contains(&closing) {
            break;
        }
        hashes += 1;
    }
    let h = "#".repeat(hashes);
    format!("r{h}\"{text}\"{h}")
}
