//! A tiny typed round trip: send HI, receive an IC message, decode both forms.
//!
//! Run with `cargo run --example courtroom`.

use std::sync::{Arc, Mutex};

use aolib::packets::{MSToClient, HI};
use aolib::{Packet, Session, SessionConfig, Side, WireMode};

fn main() -> Result<(), aolib::Error> {
    let sent = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&sent);
    let mut session = Session::server(SessionConfig::new(move |wire| {
        sink.lock().unwrap().push(wire);
    }));

    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let out = Arc::clone(&seen);
    session.on::<MSToClient, _>(move |packet| {
        out.lock()
            .unwrap()
            .push(format!("{}: {}", packet.character, packet.message));
    })?;

    session.send(&HI {
        hdid: "example-hardware-id".to_string(),
        ..Default::default()
    })?;

    let incoming = MSToClient {
        character: "Phoenix".to_string(),
        emote: "normal".to_string(),
        message: "Objection!".to_string(),
        side: Side::Def,
        char_id: 1.0,
        ..Default::default()
    };
    session.receive(&aolib::encode(&incoming, WireMode::Fanta)?);

    println!("outbound: {:?}", sent.lock().unwrap());
    println!("handled:  {:?}", seen.lock().unwrap());
    println!("header:   {}", MSToClient::HEADER);
    Ok(())
}
