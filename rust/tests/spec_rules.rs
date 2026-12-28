//! Rules of the spec that a conformance vector cannot hold: refused frames,
//! typed optional fields and free-text positions, and the player mark.

use std::sync::{Arc, Mutex};

use aolib::packets::{MSToClient, MSToServer, BN, SD, SP};
use aolib::{add_player_mark, decode, encode, split_player_mark, Session, SessionConfig, Side};
use aolib::{ShoutModifier, WireMode};

const MIN_SLOTS: usize = 15;
const CHAR_ID_SLOT: usize = 8;
const MS_SLOTS: [&str; MIN_SLOTS] = [
    "1", "", "Phoenix", "normal", "hi", "wit", "", "0", "2", "0", "0", "0", "0", "0", "0",
];

fn frame(slots: &[&str]) -> String {
    format!("MS#{}#%", slots.join("#"))
}

fn with_slot(index: usize, text: &'static str) -> String {
    let mut slots = MS_SLOTS;
    slots[index] = text;
    frame(&slots)
}

#[test]
fn ms_to_client_needs_its_minimum_of_slots() {
    let packet: MSToClient = decode(&frame(&MS_SLOTS)).expect("enough slots");
    assert_eq!(packet.message, "hi");
    assert!(decode::<MSToClient>(&frame(&MS_SLOTS[1..])).is_err());
}

#[test]
fn slots_that_are_no_number_are_refused() {
    for wire in [
        with_slot(CHAR_ID_SLOT, ""),
        with_slot(CHAR_ID_SLOT, "abc"),
        with_slot(0, "x"),
        with_slot(0, ""),
    ] {
        assert!(decode::<MSToClient>(&wire).is_err(), "{wire}");
    }
}

#[test]
fn position_is_free_text() {
    for text in ["the #gallery", "wit"] {
        let packet = SP {
            side: text.into(),
            ..SP::default()
        };
        for mode in [WireMode::Fanta, WireMode::Json] {
            let wire = encode(&packet, mode).expect("encode");
            assert_eq!(decode::<SP>(&wire).expect("decode"), packet);
        }
    }
    assert_eq!(Side::from("wit"), Side::Wit);
    assert_eq!(Side::from("balcony"), Side::Other("balcony".to_string()));
}

#[test]
fn absent_position_is_not_an_empty_one() {
    for (wire, position) in [("BN#gothic#%", None), ("BN#gothic##%", Some(String::new()))] {
        let packet: BN = decode(wire).expect("decode");
        assert_eq!(packet.position, position);
        assert_eq!(encode(&packet, WireMode::Fanta).expect("encode"), wire);
    }
}

#[test]
fn unset_optional_before_a_set_one_is_an_empty_slot() {
    let packet = MSToServer {
        slide: Some(true),
        ..MSToServer::default()
    };
    let wire = encode(&packet, WireMode::Fanta).expect("encode");
    assert!(wire.ends_with("#||##1#%"), "{wire}");
}

#[test]
fn custom_shout_is_written_only_with_a_shout() {
    let mut packet = MSToServer {
        custom_shout: Some("x".to_string()),
        ..MSToServer::default()
    };
    let wire = encode(&packet, WireMode::Fanta).expect("encode");
    assert!(!wire.contains("&x"), "{wire}");

    packet.shout_modifier = ShoutModifier::Custom;
    let wire = encode(&packet, WireMode::Fanta).expect("encode");
    assert!(wire.contains("#4&x#"), "{wire}");
}

#[test]
fn list_item_must_not_contain_the_separator() {
    let list = |positions: &[&str]| SD {
        positions: positions.iter().map(|text| text.to_string()).collect(),
        ..SD::default()
    };
    assert_eq!(
        encode(&list(&["def", "pro"]), WireMode::Fanta).expect("encode"),
        "SD#def*pro#%"
    );
    assert!(encode(&list(&["a*b"]), WireMode::Fanta).is_err());
}

#[test]
fn json_only_packet_is_an_unknown_header_in_fantacode() {
    let unknown = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&unknown);
    let mut config = SessionConfig::new(|_| {});
    config.on_unknown_header = Some(Box::new(move |header: &str, _: &str| {
        seen.lock().expect("lock").push(header.to_string());
    }));
    let mut session = if aolib::packets::s2c_schema_id("GP").is_some() {
        Session::server(config)
    } else {
        Session::client(config)
    };
    session.receive("GP#x#%");
    assert_eq!(*unknown.lock().expect("lock"), ["GP"]);
}

#[test]
fn player_mark_round_trip() {
    for packet in ["MC#song.opus#3#%", r#"{"$header":"MC"}"#] {
        for player in [0, 12, i32::MAX] {
            let marked = add_player_mark(player, packet).expect("mark");
            assert_eq!(marked, format!("@{player}#{packet}"));
            assert_eq!(split_player_mark(&marked), (Some(player), packet));
        }
    }
    assert!(add_player_mark(-1, "MC#%").is_err());
}

#[test]
fn frame_without_a_valid_mark_is_unchanged() {
    let too_big = format!("@{}#MC#x#%", i64::from(i32::MAX) + 1);
    for frame in [
        "MC#x#%",
        "@-1#MC#x#%",
        "@+1#MC#x#%",
        "@#MC#x#%",
        "@12",
        "@1a#x#%",
        "",
        "@",
        &too_big,
    ] {
        assert_eq!(split_player_mark(frame), (None, frame));
    }
}
