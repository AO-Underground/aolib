//! Encode/decode edge cases beyond the shared conformance vectors.

use serde_json::{json, Map};

use aolib::packets::{HPToClient, MCToClient, MSToClient, MSToServer, RTToServer, ARUP, BB, HI};
use aolib::{
    decode, decode_value, encode, encode_value, escape_fanta, packets, unescape_fanta,
    AreaUpdateType, MusicChannel, MusicEffects, RTAnimation, Side, WireMode,
};

#[test]
fn escape_roundtrip() {
    let raw = "a#b&c%d$e";
    let escaped = escape_fanta(raw);
    assert_eq!(escaped, "a<num>b<and>c<percent>d<dollar>e");
    assert_eq!(unescape_fanta(&escaped), raw);
}

#[test]
fn fanta_escapes_strings() {
    let packet = BB {
        message: "a#b&c%d$e".to_string(),
        ..Default::default()
    };
    assert_eq!(
        encode(&packet, WireMode::Fanta).expect("encode BB"),
        "BB#a<num>b<and>c<percent>d<dollar>e#%"
    );
    let decoded: BB = decode("BB#a<num>b#%").expect("decode BB");
    assert_eq!(decoded.message, "a#b");
}

#[test]
fn json_order_and_sorted_extras() {
    let mut extras = Map::new();
    extras.insert("z".to_string(), json!(1));
    extras.insert("a".to_string(), json!(2));
    let packet = HI {
        hdid: "x".to_string(),
        extras,
    };
    assert_eq!(
        encode(&packet, WireMode::Json).expect("encode HI"),
        r#"{"$header":"HI","hdid":"x","a":2,"z":1}"#
    );
}

#[test]
fn extras_cannot_collide_with_schema_fields() {
    let mut extras = Map::new();
    extras.insert("hdid".to_string(), json!("y"));
    let packet = HI {
        hdid: "x".to_string(),
        extras,
    };
    let err = encode(&packet, WireMode::Json).expect_err("collision must fail");
    assert!(err.message().contains("collides"));
}

#[test]
fn json_extras_decode_and_reencode() {
    let schema_id = packets::c2s_schema_id("HI").expect("HI schema");
    let value = decode_value(schema_id, r#"{"$header":"HI","hdid":"x","blips":"male"}"#)
        .expect("decode HI json");
    assert_eq!(value["$extras"]["blips"], json!("male"));

    // Extras are JSON-only: FantaCode drops them.
    assert_eq!(
        encode_value(schema_id, &value, WireMode::Fanta).expect("fanta"),
        "HI#x#%"
    );
    let json_wire = encode_value(schema_id, &value, WireMode::Json).expect("json");
    assert!(json_wire.ends_with(r#""blips":"male"}"#), "{json_wire}");
}

#[test]
fn suffix_pair_order_roundtrips() {
    let wire = "MS#1##Phoenix#normal#Take that!#def##0#12#0#0#0#0#0#0##4^1#0&0#0#0#0####0#||#%";
    let packet: MSToServer = decode(wire).expect("decode MS");
    assert_eq!(packet.paired_charid, 4.0);
    assert_eq!(packet.paired_order, 1);
    assert_eq!(encode(&packet, WireMode::Fanta).expect("encode MS"), wire);
}

#[test]
fn default_pair_order_has_no_suffix() {
    let mut packet = MSToServer {
        character: "Phoenix".to_string(),
        emote: "normal".to_string(),
        message: "hi".to_string(),
        side: Side::Def,
        char_id: 1.0,
        paired_charid: -1.0,
        ..Default::default()
    };
    packet.paired_order = 0;
    let wire = encode(&packet, WireMode::Fanta).expect("encode MS");
    assert!(!wire.contains("-1^0"), "{wire}");
}

#[test]
fn wire_bits_pack_and_unpack() {
    let packet = MCToClient {
        name: "Cornered.opus".to_string(),
        char_id: 12.0,
        showname: "Wright".to_string(),
        looping: true,
        channel: MusicChannel::Music,
        effects: MusicEffects {
            fade_in: true,
            fade_out: true,
            sync_position: false,
            ..MusicEffects::default()
        },
        ..Default::default()
    };
    assert_eq!(
        encode(&packet, WireMode::Fanta).expect("encode MC"),
        "MC#Cornered.opus#12#Wright#1#0#3#%"
    );
}

#[test]
fn effect_uses_pipe_separator() {
    let ms: MSToClient = decode(
        r#"{"$header":"MS","character":"Phoenix","emote":"normal","message":"hi","side":"pro","char_id":1,"effect":{"name":"realization","folder":"custom","sound":"realize.wav"}}"#,
    )
    .expect("decode MS");
    let wire = encode(&ms, WireMode::Fanta).expect("encode MS");
    assert!(wire.contains("#realization|custom|realize.wav#%"), "{wire}");
}

#[test]
fn arup_codec() {
    let packet = ARUP {
        update_type: AreaUpdateType::PlayerCount,
        update_data: vec![json!(4), json!(3), json!(0)],
        ..Default::default()
    };
    assert_eq!(
        encode(&packet, WireMode::Fanta).expect("encode ARUP"),
        "ARUP#0#4#3#0#%"
    );

    let status = ARUP {
        update_type: AreaUpdateType::Status,
        update_data: vec![json!("IDLE"), json!("A & B")],
        ..Default::default()
    };
    assert_eq!(
        encode(&status, WireMode::Fanta).expect("encode ARUP"),
        "ARUP#1#IDLE#A <and> B#%"
    );

    let decoded: ARUP = decode("ARUP#2#Phoenix <and> Maya#FREE#%").expect("decode ARUP");
    assert_eq!(
        decoded.update_data,
        vec![json!("Phoenix & Maya"), json!("FREE")]
    );
}

#[test]
fn rt_codec() {
    let cases = [
        (RTAnimation::WitnessTestimony, "", "RT#testimony1#0#%"),
        (RTAnimation::EndAnimation, "", "RT#testimony1#1#%"),
        (RTAnimation::CrossExamination, "", "RT#testimony2#0#%"),
        (RTAnimation::NotGuilty, "", "RT#judgeruling#0#%"),
        (RTAnimation::Guilty, "", "RT#judgeruling#1#%"),
        (
            RTAnimation::Custom,
            "knock & enter",
            "RT#knock <and> enter#%",
        ),
    ];
    for (animation, name, wire) in cases {
        let packet = RTToServer {
            animation,
            name: name.to_string(),
            ..Default::default()
        };
        assert_eq!(
            encode(&packet, WireMode::Fanta).expect("encode RT"),
            wire,
            "{animation:?}"
        );
        let decoded: RTToServer = decode(wire).expect("decode RT");
        assert_eq!(decoded.animation, animation);
        if animation == RTAnimation::Custom {
            assert_eq!(decoded.name, name);
        }
    }

    assert!(decode::<RTToServer>("RT#%").is_err());
    assert!(decode::<RTToServer>("RT#judgeruling#2#%").is_err());
}

#[test]
fn typed_roundtrip() {
    let packet = MSToClient {
        character: "Phoenix".to_string(),
        emote: "normal".to_string(),
        message: "Objection!#1".to_string(),
        side: Side::Def,
        char_id: 1.0,
        ..Default::default()
    };
    let wire = encode(&packet, WireMode::Fanta).expect("encode MS");
    let decoded: MSToClient = decode(&wire).expect("decode MS");
    assert_eq!(decoded, packet);
}

#[test]
fn read_header_both_formats() {
    assert_eq!(aolib::read_header("MS#1#%").expect("fanta header"), "MS");
    assert_eq!(
        aolib::read_header(r#"{"$header":"MS"}"#).expect("json header"),
        "MS"
    );
    assert!(aolib::read_header(r#"{"nope":true}"#).is_err());
}

#[test]
fn validation_errors() {
    let hi = packets::c2s_schema_id("HI").expect("HI schema");
    assert!(decode_value(hi, "HI#%").is_err(), "hdid is required");

    let pv = packets::s2c_schema_id("PV").expect("PV schema");
    assert!(
        decode_value(pv, "PV#abc#CID#1#%").is_err(),
        "player_id must be a number"
    );

    let hp = packets::s2c_schema_id("HP").expect("HP schema");
    assert!(decode_value(hp, "HP#1#11#%").is_err(), "value is 0..=10");
    assert!(decode_value(hp, "HP#9#1#%").is_err(), "bar is an enum");

    let packet = HPToClient {
        bar: aolib::PenaltyBar::Defense,
        value: 5,
        ..Default::default()
    };
    assert_eq!(
        encode(&packet, WireMode::Fanta).expect("encode HP"),
        "HP#1#5#%"
    );
}

#[test]
fn header_mismatch_errors() {
    let hi = packets::c2s_schema_id("HI").expect("HI schema");
    assert!(decode_value(hi, r#"{"$header":"BB","message":"x"}"#).is_err());
    let packet = json!({ "$header": "BB", "hdid": "x" });
    assert!(encode_value(hi, &packet, WireMode::Fanta).is_err());
}
