//! Interop conformance: this binding against the shared vectors in
//! `conformance/`. Every binding runs the same files, so passing them means
//! the bindings emit and accept identical wire data (they interoperate).

use std::path::PathBuf;

use serde_json::Value;

use aolib::{packets, WireMode};

#[derive(serde::Deserialize)]
struct Vector {
    id: String,
    header: String,
    receiver: String,
    fanta: String,
    json: Value,
}

fn conformance_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("conformance")
        .join(name)
}

fn schema_for(vector: &Vector) -> &'static str {
    match vector.receiver.as_str() {
        "server" => packets::c2s_schema_id(&vector.header),
        "client" => packets::s2c_schema_id(&vector.header),
        other => panic!("{}: unknown receiver {other:?}", vector.id),
    }
    .unwrap_or_else(|| panic!("{}: no schema for header {}", vector.id, vector.header))
}

#[test]
fn conformance_vectors() {
    let path = conformance_path("vectors.json");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        eprintln!(
            "skipping conformance vectors; {} is unavailable",
            path.display()
        );
        return;
    };
    let vectors: Vec<Vector> = serde_json::from_str(&raw).expect("parse vectors");
    assert!(!vectors.is_empty(), "no conformance vectors found");

    for vector in &vectors {
        let schema_id = schema_for(vector);
        let json_wire = serde_json::to_string(&vector.json).expect("serialize vector json");

        let from_json = aolib::decode_value(schema_id, &json_wire)
            .unwrap_or_else(|err| panic!("{}: decode json: {err}", vector.id));
        let from_fanta = aolib::decode_value(schema_id, &vector.fanta)
            .unwrap_or_else(|err| panic!("{}: decode fanta: {err}", vector.id));
        assert_eq!(
            from_fanta, from_json,
            "{}: wire forms decode to different packets",
            vector.id
        );

        let got_fanta = aolib::encode_value(schema_id, &from_json, WireMode::Fanta)
            .unwrap_or_else(|err| panic!("{}: encode fanta: {err}", vector.id));
        assert_eq!(got_fanta, vector.fanta, "{}: fanta mismatch", vector.id);

        let got_json = aolib::encode_value(schema_id, &from_json, WireMode::Json)
            .unwrap_or_else(|err| panic!("{}: encode json: {err}", vector.id));
        assert_eq!(got_json, json_wire, "{}: json mismatch", vector.id);
    }
}

#[test]
fn lenient_decoding() {
    let path = conformance_path("lenient.json");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        eprintln!(
            "skipping lenient vectors; {} is unavailable",
            path.display()
        );
        return;
    };
    let vectors: Vec<Vector> = serde_json::from_str(&raw).expect("parse lenient vectors");

    for vector in &vectors {
        let schema_id = schema_for(vector);
        let json_wire = serde_json::to_string(&vector.json).expect("serialize vector json");
        let from_json = aolib::decode_value(schema_id, &json_wire)
            .unwrap_or_else(|err| panic!("{}: decode json: {err}", vector.id));
        let from_fanta = aolib::decode_value(schema_id, &vector.fanta)
            .unwrap_or_else(|err| panic!("{}: decode fanta: {err}", vector.id));
        assert_eq!(
            from_fanta, from_json,
            "{}: fanta decodes differently from json",
            vector.id
        );
    }
}
