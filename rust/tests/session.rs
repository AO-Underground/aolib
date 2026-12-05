//! Session behaviours: direction checks, typed dispatch, auto-JSON, and the
//! custom-packet channel.

use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use aolib::packets::{MSToClient, MSToServer, HI};
use aolib::{register_packet, unregister_packet, PacketOptions, Session, SessionConfig, Side};

fn session_config() -> (Arc<Mutex<Vec<String>>>, SessionConfig) {
    let sent = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&sent);
    let config = SessionConfig::new(move |wire| sink.lock().unwrap().push(wire));
    (sent, config)
}

#[test]
fn server_session_sends_c2s_and_rejects_wrong_direction() {
    let (sent, config) = session_config();
    let session = Session::server(config);

    session
        .send(&HI {
            hdid: "abc123".to_string(),
            ..Default::default()
        })
        .expect("send HI");
    assert_eq!(sent.lock().unwrap().as_slice(), ["HI#abc123#%".to_string()]);

    let err = session
        .send(&MSToClient::default())
        .expect_err("MS is server -> client");
    assert!(err.message().contains("server -> client"));
}

#[test]
fn server_session_receives_typed_s2c() {
    let (_sent, config) = session_config();
    let mut session = Session::server(config);

    let seen = Arc::new(Mutex::new(None));
    let out = Arc::clone(&seen);
    session
        .on::<MSToClient, _>(move |packet| {
            *out.lock().unwrap() = Some(packet.message.clone());
        })
        .expect("register MS handler");

    session.receive(
        "MS#1##Phoenix#normal#Gotcha!#pro##0#2#0#0#0#0#0#2#Nick#-1###0&0#0&0#0#0#0#0####0#realization|custom|realize.wav#%",
    );
    assert_eq!(seen.lock().unwrap().as_deref(), Some("Gotcha!"));

    let err = session
        .on::<MSToServer, _>(|_| {})
        .expect_err("MS to server is wrong for a remote-server session");
    assert!(err.message().contains("client -> server"));
}

#[test]
fn client_session_switches_to_json_on_first_json_frame() {
    let (sent, config) = session_config();
    let mut session = Session::client(config);

    session.receive(r#"{"$header":"HI","hdid":"abc"}"#);
    assert!(session.json_mode());

    session
        .send(&MSToClient {
            character: "Phoenix".to_string(),
            emote: "normal".to_string(),
            message: "Hi".to_string(),
            side: Side::Def,
            char_id: 1.0,
            ..Default::default()
        })
        .expect("send MS");

    let wire = sent.lock().unwrap()[0].clone();
    let parsed: Value = serde_json::from_str(&wire).expect("json wire");
    assert_eq!(parsed["$header"], json!("MS"));
    assert_eq!(parsed["character"], json!("Phoenix"));
    assert!(parsed.get("effect").is_some(), "defaults are included");
}

#[test]
fn server_session_switches_to_json_on_decryptor() {
    let (_sent, config) = session_config();
    let mut session = Session::server(config);
    session.receive("decryptor#JSON#%");
    assert!(session.json_mode());
}

#[test]
fn hooks_fire_for_malformed_unknown_and_decode_errors() {
    let malformed = Arc::new(Mutex::new(0));
    let unknown = Arc::new(Mutex::new(0));
    let decode_errors = Arc::new(Mutex::new(0));

    let malformed_hook = Arc::clone(&malformed);
    let unknown_hook = Arc::clone(&unknown);
    let decode_hook = Arc::clone(&decode_errors);
    let mut config = SessionConfig::new(|_| {});
    config.on_malformed_frame = Some(Box::new(move |_, _| {
        *malformed_hook.lock().unwrap() += 1;
    }));
    config.on_unknown_header = Some(Box::new(move |_, _| {
        *unknown_hook.lock().unwrap() += 1;
    }));
    config.on_decode_error = Some(Box::new(move |_, _, _| {
        *decode_hook.lock().unwrap() += 1;
    }));

    let mut session = Session::server(config);
    session.receive("{\"broken\"");
    session.receive("ZZZ#x#%");
    session.receive("ID#not-a-number#%");

    assert_eq!(*malformed.lock().unwrap(), 1);
    assert_eq!(*unknown.lock().unwrap(), 1);
    assert_eq!(*decode_errors.lock().unwrap(), 1);
}

#[test]
fn custom_packets_flow_through_session() {
    let header = "GPSESSIONTEST";
    register_packet(header, PacketOptions::json_only()).expect("register custom");

    let (sent, config) = session_config();
    let mut session = Session::client(config);
    session.set_json_mode(true);

    session
        .send_custom(&json!({ "$header": header, "group_id": "1" }))
        .expect("send custom");
    assert_eq!(
        sent.lock().unwrap()[0],
        format!(r#"{{"$header":"{header}","group_id":"1"}}"#)
    );

    let seen = Arc::new(Mutex::new(None));
    let out = Arc::clone(&seen);
    session
        .on_custom(header, move |packet| {
            *out.lock().unwrap() = Some(packet.clone());
        })
        .expect("register custom handler");
    session.receive(&format!(r#"{{"$header":"{header}","group_id":"2"}}"#));
    assert_eq!(
        seen.lock().unwrap().as_ref().unwrap()["group_id"],
        json!("2")
    );

    assert!(session.on_custom("MS", |_| {}).is_err());
    unregister_packet(header);
}
