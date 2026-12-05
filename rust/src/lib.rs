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
//! let packet: MSToClient = aolib::decode("MS#Phoenix#normal#Objection!#def#1#%").unwrap();
//! let wire = aolib::encode(&packet, WireMode::Fanta).unwrap();
//! assert_eq!(wire, "MS#Phoenix#normal#Objection!#def#1#0#0#0#0#0#0#0#0#0#0#0#0#0#0#0#0#||#0#0#0#0#0#0#%");
//! ```

#![forbid(unsafe_code)]

pub mod error;
pub mod wire;

pub use error::Error;
pub use wire::WireMode;
