//! The generated dispatch tables must contain exactly the packets defined in
//! `spec/`, no more and no fewer, in the correct direction.
//!
//! Reads the schemas directly rather than the generated code, so a codegen bug
//! that silently drops a packet is caught here instead of being reproduced by
//! the determinism check.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::Value;

use aolib::packets;

fn spec_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("spec")
        .join("packets")
        .join("schemas")
}

fn spec_sets() -> (BTreeSet<String>, BTreeSet<String>) {
    let dir = spec_dir();
    let mut c2s = BTreeSet::new();
    let mut s2c = BTreeSet::new();
    for entry in std::fs::read_dir(&dir).expect("read spec packets") {
        let entry = entry.expect("dir entry");
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".schema.json") {
            continue;
        }
        let raw = std::fs::read_to_string(entry.path()).expect("read schema");
        let schema: Value = serde_json::from_str(&raw).expect("parse schema");
        let header = schema
            .get("properties")
            .and_then(|props| props.get("$header"))
            .and_then(|header| header.get("const"))
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("{name}: missing $header const"));
        match schema.get("x-receiver").and_then(Value::as_str) {
            Some("server") => {
                c2s.insert(header.to_string());
            }
            Some("client") => {
                s2c.insert(header.to_string());
            }
            other => panic!("{name}: bad x-receiver {other:?}"),
        }
    }
    (c2s, s2c)
}

fn table_headers(table: &'static [(&'static str, &'static str)]) -> BTreeSet<String> {
    table.iter().map(|(header, _)| header.to_string()).collect()
}

#[test]
fn dispatch_covers_spec() {
    let (c2s, s2c) = spec_sets();
    assert_eq!(table_headers(packets::C2S), c2s, "c2s registry mismatch");
    assert_eq!(table_headers(packets::S2C), s2c, "s2c registry mismatch");
}

#[test]
fn every_schema_is_embedded() {
    let dir = spec_dir();
    for entry in std::fs::read_dir(dir).expect("read spec packets") {
        let entry = entry.expect("dir entry");
        let raw = std::fs::read_to_string(entry.path()).expect("read schema");
        let schema: Value = serde_json::from_str(&raw).expect("parse schema");
        let id = schema
            .get("$id")
            .and_then(Value::as_str)
            .expect("schema $id");
        assert!(aolib::schema::schema(id).is_some(), "{id} is not embedded");
    }
}
