//! Custom packet behaviours: schema-driven, JSON-only, and overrides.

use serde_json::{json, Map, Value};

use aolib::{
    decode_custom, encode_custom, register_packet, unregister_packet, FantaForm, JsonForm,
    PacketOptions, WireMode,
};

#[test]
fn rejects_spec_headers() {
    let err = register_packet("MS", PacketOptions::json_only()).expect_err("MS is a spec header");
    assert!(err.message().contains("spec packet"));
}

#[test]
fn json_only_roundtrip() {
    let header = "GPRUSTTEST";
    register_packet(header, PacketOptions::json_only()).expect("register json-only");
    let packet = json!({
        "$header": header,
        "group_id": "100",
        "members": [{ "uid": 1, "name": "Phoenix" }],
        "z": 1,
        "a": 2,
        "$extras": { "blips": "male" }
    });

    let wire = encode_custom(&packet, WireMode::Json).expect("encode json");
    assert_eq!(
        wire,
        r#"{"$header":"GPRUSTTEST","group_id":"100","members":[{"uid":1,"name":"Phoenix"}],"z":1,"a":2,"blips":"male"}"#
    );
    let decoded = decode_custom(header, &wire)
        .expect("decode json")
        .expect("registered");
    assert_eq!(decoded["group_id"], json!("100"));

    let err = encode_custom(&packet, WireMode::Fanta).expect_err("JSON-only cannot do fanta");
    assert!(err.message().contains("JSON-only"));
    assert!(decode_custom(header, &format!("{header}#x#%"))
        .expect("decode fanta")
        .is_none());

    unregister_packet(header);
    assert!(decode_custom(header, &wire).expect("lookup").is_none());
}

#[test]
fn fanta_and_json_overrides() {
    let header = "MYRUSTTEST";
    register_packet(
        header,
        PacketOptions {
            schema: None,
            fanta: Some(FantaForm {
                encode: Box::new(|fields| {
                    let a = fields.get("a").and_then(Value::as_str).unwrap_or("");
                    let b = fields.get("b").and_then(Value::as_str).unwrap_or("");
                    Ok(vec![format!("{a}^{b}")])
                }),
                decode: Box::new(|args| {
                    let mut map = Map::new();
                    let (a, b) = args
                        .first()
                        .map(|slot| slot.split_once('^').unwrap_or((slot.as_str(), "")))
                        .unwrap_or(("", ""));
                    map.insert("a".to_string(), Value::String(a.to_string()));
                    map.insert("b".to_string(), Value::String(b.to_string()));
                    Ok(map)
                }),
            }),
            json: Some(JsonForm {
                encode: Box::new(|fields| {
                    let a = fields.get("a").and_then(Value::as_str).unwrap_or("");
                    let b = fields.get("b").and_then(Value::as_str).unwrap_or("");
                    Ok(format!(r#"{{"a":{a:?},"b":{b:?}}}"#))
                }),
                decode: Box::new(|raw| {
                    let _: Value = serde_json::from_str(raw)?;
                    let mut map = Map::new();
                    map.insert("a".to_string(), Value::String("a".to_string()));
                    map.insert("b".to_string(), Value::String("b".to_string()));
                    Ok(map)
                }),
            }),
        },
    )
    .expect("register overrides");

    let packet = json!({ "$header": header, "a": "one", "b": "two" });
    assert_eq!(
        encode_custom(&packet, WireMode::Fanta).expect("encode fanta"),
        format!("{header}#one^two#%")
    );
    assert_eq!(
        encode_custom(&packet, WireMode::Json).expect("encode json"),
        format!(r#"{{"$header":"{header}","a":"one","b":"two"}}"#)
    );

    let decoded = decode_custom(header, &format!("{header}#one^two#%"))
        .expect("decode fanta")
        .expect("registered");
    assert_eq!(decoded["a"], json!("one"));
    assert_eq!(decoded["b"], json!("two"));

    unregister_packet(header);
}
