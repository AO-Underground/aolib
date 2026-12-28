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
    /// None for a packet without a FantaCode form (`x-json-only`).
    fanta: Option<String>,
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

/// The vectors of `files`; none in a checkout without `conformance/`.
fn load_vectors(files: &[&str]) -> Vec<Vector> {
    let mut vectors = Vec::new();
    for file in files {
        let path = conformance_path(file);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            eprintln!("skipping {}: it is unavailable", path.display());
            continue;
        };
        let part: Vec<Vector> = serde_json::from_str(&raw).expect("parse vectors");
        assert!(!part.is_empty(), "{file} has no vectors");
        vectors.extend(part);
    }
    vectors
}

#[test]
fn conformance_vectors() {
    let vectors = load_vectors(&["vectors.json", "extended.json"]);

    for vector in &vectors {
        let schema_id = schema_for(vector);
        let json_wire = serde_json::to_string(&vector.json).expect("serialize vector json");

        let from_json = aolib::decode_value(schema_id, &json_wire)
            .unwrap_or_else(|err| panic!("{}: decode json: {err}", vector.id));
        let got_fanta = aolib::encode_value(schema_id, &from_json, WireMode::Fanta);
        if let Some(fanta) = &vector.fanta {
            let from_fanta = aolib::decode_value(schema_id, fanta)
                .unwrap_or_else(|err| panic!("{}: decode fanta: {err}", vector.id));
            assert_eq!(
                from_fanta, from_json,
                "{}: wire forms decode to different packets",
                vector.id
            );
            let got_fanta =
                got_fanta.unwrap_or_else(|err| panic!("{}: encode fanta: {err}", vector.id));
            assert_eq!(got_fanta, *fanta, "{}: fanta mismatch", vector.id);
        } else {
            assert!(got_fanta.is_err(), "{}: has no FantaCode form", vector.id);
        }

        let got_json = aolib::encode_value(schema_id, &from_json, WireMode::Json)
            .unwrap_or_else(|err| panic!("{}: encode json: {err}", vector.id));
        assert_eq!(got_json, json_wire, "{}: json mismatch", vector.id);
    }
}

#[test]
fn lenient_decoding() {
    let vectors = load_vectors(&["lenient.json", "lenient-extended.json"]);

    for vector in &vectors {
        let schema_id = schema_for(vector);
        let json_wire = serde_json::to_string(&vector.json).expect("serialize vector json");
        let from_json = aolib::decode_value(schema_id, &json_wire)
            .unwrap_or_else(|err| panic!("{}: decode json: {err}", vector.id));
        let fanta = vector.fanta.as_deref().expect("a lenient FantaCode form");
        let from_fanta = aolib::decode_value(schema_id, fanta)
            .unwrap_or_else(|err| panic!("{}: decode fanta: {err}", vector.id));
        assert_eq!(
            from_fanta, from_json,
            "{}: fanta decodes differently from json",
            vector.id
        );
    }
}
