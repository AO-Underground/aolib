//! The Attorney Online 2 wire protocol, generated from the canonical `spec/`.
//!
//! This crate is the Rust binding of `aolib`. It owns every packet schema,
//! both wire formats (FantaCode and the JSON envelope), encode/decode,
//! schema validation and defaults, custom packets, and the session layer.
//!
//! Packet types are generated from `spec/` and live under [`packets`]; enums
//! and shared types are re-exported at the root.
//!
//! ```ignore
//! use aolib::{packets::MSToClient, WireMode};
//!
//! let packet: MSToClient = aolib::decode(
//!     "MS#1##Phoenix#normal#Gotcha!#pro##0#2#0#0#0#0#0#2#Nick#-1###0&0#0&0#0#0#0#0####0#realization|custom|realize.wav#%",
//! )
//! .unwrap();
//! assert_eq!(packet.message, "Gotcha!");
//! let wire = aolib::encode(&packet, WireMode::Fanta).unwrap();
//! ```

#![forbid(unsafe_code)]

pub mod charini;
mod codecs;
pub mod custom;
pub mod decode;
pub mod encode;
pub mod error;
pub mod fanta;
#[allow(clippy::all, dead_code)]
pub mod generated;
pub mod playermark;
pub mod schema;
pub mod session;
pub mod ticks;
pub mod wire;

use serde::de::DeserializeOwned;
use serde::Serialize;

pub use charini::{parse_char_ini, CharEmote, CharIni, CharIniOptions};
pub use custom::{
    decode_custom, encode_custom, register_packet, unregister_packet, FantaDecode, FantaEncode,
    FantaForm, JsonDecode, JsonEncode, JsonForm, PacketOptions,
};
pub use decode::{decode_value, decode_with_schema, read_header};
pub use encode::{encode_value, encode_with_schema};
pub use error::Error;
pub use fanta::{escape_fanta, unescape_fanta};
pub use generated::packets;
pub use generated::{enums::*, types::*};
pub use playermark::{add_player_mark, split_player_mark};
pub use session::{
    DecodeErrorHook, EncodeErrorHook, HandlerErrorHook, MalformedFrameHook, Session, SessionConfig,
    UnhandledHook, UnknownHeaderHook,
};
pub use ticks::{ms_to_ticks, ticks_to_ms, TICK_MS};
pub use wire::{Receiver, WireMode};

/// JSON keys a packet's schema does not define; FantaCode never carries them.
pub type Extras = serde_json::Map<String, serde_json::Value>;

/// A generated spec packet.
pub trait Packet: Serialize + DeserializeOwned + Default + Sized {
    /// The wire header (`"MS"`, `"HP"`, `"askchaa"`, ...).
    const HEADER: &'static str;
    /// Which side receives this packet on the wire.
    const RECEIVER: Receiver;
    /// The schema's absolute-path `$id`.
    const SCHEMA_ID: &'static str;

    /// JSON keys the schema does not define.
    fn extras(&self) -> &Extras;
    /// Mutable access to the packet's extras.
    fn extras_mut(&mut self) -> &mut Extras;
}

/// Encodes a generated packet in `mode`.
pub fn encode<P: Packet>(packet: &P, mode: WireMode) -> Result<String, Error> {
    let value = serde_json::to_value(packet)?;
    encode_value(P::SCHEMA_ID, &value, mode)
}

/// Decodes a wire frame into a generated packet.
pub fn decode<P: Packet>(wire: &str) -> Result<P, Error> {
    let value = decode_value(P::SCHEMA_ID, wire)?;
    serde_json::from_value(value).map_err(Into::into)
}
