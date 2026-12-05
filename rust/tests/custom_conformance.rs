//! Custom packet conformance: `conformance/custom.json` pins one schema-driven
//! custom packet (`XC`) in both wire forms.

use std::path::PathBuf;

use serde_json::Value;

use aolib::WireMode;

#[derive(serde::Deserialize)]
struct Fixture {
    schema: Value,
    vectors: Vec<Vector>,
}

#[derive(serde::Deserialize)]
struct Vector {
    id: String,
    fanta: String,
    json: Value,
}

#[test]
fn custom_packet_conformance() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("conformance")
        .join("custom.json");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        eprintln!("skipping custom vectors; {} is unavailable", path.display());
        return;
    };
    let fixture: Fixture = serde_json::from_str(&raw).expect("parse custom fixture");
    aolib::register_packet("XC", aolib::PacketOptions::schema(fixture.schema))
        .expect("register XC");

    for vector in &fixture.vectors {
        let json_wire = serde_json::to_string(&vector.json).expect("serialize custom json");
        let from_json = aolib::decode_custom("XC", &json_wire)
            .expect("decode custom json")
            .expect("XC is registered");
        let from_fanta = aolib::decode_custom("XC", &vector.fanta)
            .expect("decode custom fanta")
            .expect("XC is registered");
        assert_eq!(
            from_fanta, from_json,
            "{}: custom wire forms differ",
            vector.id
        );
        assert_eq!(
            aolib::encode_custom(&from_json, WireMode::Fanta).expect("encode custom fanta"),
            vector.fanta,
            "{}: custom fanta mismatch",
            vector.id
        );
        assert_eq!(
            aolib::encode_custom(&from_json, WireMode::Json).expect("encode custom json"),
            json_wire,
            "{}: custom json mismatch",
            vector.id
        );
    }
}
