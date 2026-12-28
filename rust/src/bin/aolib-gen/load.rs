//! Read `spec/` into the codegen's data model.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use serde_json::Value;

/// Which side receives a packet on the wire (`x-receiver`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Receiver {
    Client,
    Server,
}

/// A string-first enum from `spec/types/`.
pub struct EnumDef {
    pub name: String,
    pub schema: Value,
    pub values: Vec<String>,
    pub wire_ints: Option<Vec<i64>>,
    /// `x-known-values`: any other text is valid too.
    pub open: bool,
    pub description: Option<String>,
}

/// A shared object type from `spec/types/`.
pub struct TypeDef {
    pub name: String,
    pub schema: Value,
    pub description: Option<String>,
}

/// One packet schema from `spec/packets/schemas/`.
pub struct PacketDef {
    pub name: String,
    pub type_name: String,
    pub header: String,
    pub receiver: Receiver,
    pub schema: Value,
    pub id: String,
    pub description: Option<String>,
}

/// Everything the emitters need.
pub struct Spec {
    pub enums: BTreeMap<String, EnumDef>,
    pub types: BTreeMap<String, TypeDef>,
    pub packets: Vec<PacketDef>,
    /// Parsed schemas keyed by `$id`, for `$ref` lookups.
    pub schemas: BTreeMap<String, Value>,
    /// Original schema text keyed by `$id`, for embedding verbatim.
    pub schema_text: BTreeMap<String, String>,
}

pub fn load(meta: &Path) -> Result<Spec, Box<dyn Error>> {
    let types_dir = meta.join("types");
    let packets_dir = meta.join("packets").join("schemas");

    let mut enums = BTreeMap::new();
    let mut types = BTreeMap::new();
    let mut schemas = BTreeMap::new();
    let mut schema_text = BTreeMap::new();

    for (name, text) in schema_files(&types_dir)? {
        let schema = parse(&text, &types_dir.join(format!("{name}.schema.json")))?;
        let id = schema_id(&schema, &format!("/types/{name}.schema.json"));
        schemas.insert(id.clone(), schema.clone());
        schema_text.insert(id, text);
        let known = schema.get("x-known-values");
        if let Some(values) = schema.get("enum").or(known).and_then(Value::as_array) {
            let open = known.is_some();
            let values = values
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(ToOwned::to_owned)
                        .ok_or_else(|| format!("{name}: enum values must be strings").into())
                })
                .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
            let wire_ints = schema
                .get("x-wire-ints")
                .and_then(Value::as_array)
                .map(|w| w.iter().filter_map(Value::as_i64).collect());
            enums.insert(
                name.clone(),
                EnumDef {
                    name,
                    description: description(&schema),
                    schema,
                    values,
                    wire_ints,
                    open,
                },
            );
        } else {
            types.insert(
                name.clone(),
                TypeDef {
                    name,
                    description: description(&schema),
                    schema,
                },
            );
        }
    }

    let mut packets = Vec::new();
    for (name, text) in schema_files(&packets_dir)? {
        let path = packets_dir.join(format!("{name}.schema.json"));
        let schema = parse(&text, &path)?;
        let header = schema
            .get("properties")
            .and_then(|p| p.get("$header"))
            .and_then(|h| h.get("const"))
            .and_then(Value::as_str)
            .ok_or_else(|| {
                format!(
                    "{}: $header.const is missing or not a string",
                    path.display()
                )
            })?
            .to_string();
        let receiver = match schema.get("x-receiver").and_then(Value::as_str) {
            Some("client") => Receiver::Client,
            Some("server") => Receiver::Server,
            other => {
                return Err(format!(
                    "{}: x-receiver must be \"client\" or \"server\", got {other:?}",
                    path.display()
                )
                .into())
            }
        };
        let id = schema_id(&schema, &format!("/packets/schemas/{name}.schema.json"));
        schemas.insert(id.clone(), schema.clone());
        schema_text.insert(id.clone(), text);
        packets.push(PacketDef {
            type_name: type_name(&name),
            name,
            header,
            receiver,
            description: description(&schema),
            schema,
            id,
        });
    }
    packets.sort_by(|a, b| a.name.cmp(&b.name));

    Ok(Spec {
        enums,
        types,
        packets,
        schemas,
        schema_text,
    })
}

fn schema_files(dir: &Path) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let Some(name) = file_name.strip_suffix(".schema.json") else {
            continue;
        };
        names.push((name.to_string(), file_name));
    }
    names.sort_by(|a, b| a.1.cmp(&b.1));

    let mut out = Vec::new();
    for (name, file_name) in names {
        let path = dir.join(&file_name);
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        out.push((name, text));
    }
    Ok(out)
}

fn parse(text: &str, path: &Path) -> Result<Value, Box<dyn Error>> {
    serde_json::from_str(text).map_err(|e| format!("{}: {e}", path.display()).into())
}

fn schema_id(schema: &Value, fallback: &str) -> String {
    schema
        .get("$id")
        .and_then(Value::as_str)
        .unwrap_or(fallback)
        .to_string()
}

fn description(schema: &Value) -> Option<String> {
    let raw = schema.get("description")?.as_str()?;
    let text = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// `askchaa` -> `Askchaa`; already-PascalCase names are preserved.
fn type_name(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}
