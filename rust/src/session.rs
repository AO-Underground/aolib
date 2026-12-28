//! Session: the role-typed, dispatch-driving surface.
//!
//! Two constructors:
//!
//! - [`Session::server`], for client-side code; the session represents the
//!   remote *server*. `send` ships client-to-server packets, `on` registers
//!   handlers for server-to-client packets.
//! - [`Session::client`], for server-side code; the session represents one
//!   remote *client*. `send` ships server-to-client packets, `on` registers
//!   handlers for client-to-server packets.
//!
//! Sessions are named for the *remote* party, so `client.send(&MCToClient{..})`
//! reads as "send MC to the client". A wrong-direction send or handler is an
//! error at the call site (and a compile-time type selection).
//!
//! Wire mode is per-session and starts at FantaCode. By default a `server()`
//! session switches outbound to JSON on `decryptor#JSON`, and a `client()`
//! session on the first inbound frame that starts with `{`. Set
//! `disable_auto_json` to leave it to [`Session::set_json_mode`].

use std::collections::HashMap;

use serde_json::Value;

use crate::custom::{decode_custom, encode_custom, is_spec_header};
use crate::decode::{decode_value, read_header};
use crate::error::Error;
use crate::fanta::is_json_only;
use crate::schema;
use crate::{encode, packets, Packet, Receiver, WireMode};

/// An inbound malformed-frame hook.
pub type MalformedFrameHook = Box<dyn Fn(&Error, &str) + Send + Sync>;
/// An unknown-header hook.
pub type UnknownHeaderHook = Box<dyn Fn(&str, &str) + Send + Sync>;
/// A decode-error hook.
pub type DecodeErrorHook = Box<dyn Fn(&str, &Error, &str) + Send + Sync>;
/// An encode-error hook.
pub type EncodeErrorHook = Box<dyn Fn(&str, &Error, &Value) + Send + Sync>;
/// An unhandled-packet hook.
pub type UnhandledHook = Box<dyn Fn(&str, &Value) + Send + Sync>;
/// A handler-error hook.
pub type HandlerErrorHook = Box<dyn Fn(&str, &Error, &Value) + Send + Sync>;

/// Session configuration: how to ship outbound bytes, plus observability hooks.
pub struct SessionConfig {
    /// Delivers one encoded wire packet to the transport (required).
    pub send: Box<dyn Fn(String) + Send + Sync>,
    /// Turns off automatic JSON negotiation.
    pub disable_auto_json: bool,
    /// Fires when an inbound frame can't be read as a packet.
    pub on_malformed_frame: Option<MalformedFrameHook>,
    /// Fires when the header isn't in this session's inbound direction.
    pub on_unknown_header: Option<UnknownHeaderHook>,
    /// Fires when a registered header fails to decode or validate.
    pub on_decode_error: Option<DecodeErrorHook>,
    /// Fires when an outgoing packet cannot be encoded; it is not sent.
    pub on_encode_error: Option<EncodeErrorHook>,
    /// Fires when a packet decoded fine but no handler is registered.
    pub on_unhandled: Option<UnhandledHook>,
    /// Fires when a registered handler returns an error.
    pub on_handler_error: Option<HandlerErrorHook>,
}

impl SessionConfig {
    /// A config with `send` and every hook unset.
    pub fn new(send: impl Fn(String) + Send + Sync + 'static) -> Self {
        Self {
            send: Box::new(send),
            disable_auto_json: false,
            on_malformed_frame: None,
            on_unknown_header: None,
            on_decode_error: None,
            on_encode_error: None,
            on_unhandled: None,
            on_handler_error: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// The session represents a remote server (client-side code).
    Server,
    /// The session represents a remote client (server-side code).
    Client,
}

type RawHandler = Box<dyn Fn(&Value) -> Result<(), Error> + Send + Sync>;

/// One logical connection with its own encoding mode and handlers.
pub struct Session {
    role: Role,
    config: SessionConfig,
    json_mode: bool,
    closed: bool,
    handlers: HashMap<&'static str, RawHandler>,
    custom_handlers: HashMap<String, RawHandler>,
}

impl Session {
    /// A session representing the remote server (used by clients).
    pub fn server(config: SessionConfig) -> Self {
        Self::new(Role::Server, config)
    }

    /// A session representing one remote client (used by servers).
    pub fn client(config: SessionConfig) -> Self {
        Self::new(Role::Client, config)
    }

    fn new(role: Role, config: SessionConfig) -> Self {
        Self {
            role,
            config,
            json_mode: false,
            closed: false,
            handlers: HashMap::new(),
            custom_handlers: HashMap::new(),
        }
    }

    /// Whether outbound packets are JSON envelopes.
    pub fn json_mode(&self) -> bool {
        self.json_mode
    }

    /// Toggles the outbound wire format. Inbound always auto-detects.
    pub fn set_json_mode(&mut self, enabled: bool) {
        self.json_mode = enabled;
    }

    /// Closes the session and drops every handler.
    pub fn close(&mut self) {
        self.closed = true;
        self.handlers.clear();
        self.custom_handlers.clear();
    }

    /// Encodes and sends a generated packet in the session's wire mode.
    pub fn send<P: Packet>(&self, packet: &P) -> Result<(), Error> {
        if self.closed {
            return Err(Error::new(format!(
                "aolib: send {} on a closed session",
                P::HEADER
            )));
        }
        let outbound = self.outbound_receiver();
        if P::RECEIVER != outbound {
            return Err(Error::new(self.wrong_direction_send(P::HEADER)));
        }
        match encode(packet, self.mode()) {
            Ok(wire) => {
                (self.config.send)(wire);
                Ok(())
            }
            Err(err) => {
                if let Some(hook) = &self.config.on_encode_error {
                    let value = serde_json::to_value(packet).unwrap_or(Value::Null);
                    hook(P::HEADER, &err, &value);
                }
                Err(err)
            }
        }
    }

    /// Encodes and sends a registered custom packet.
    pub fn send_custom(&self, packet: &Value) -> Result<(), Error> {
        if self.closed {
            return Err(Error::new("aolib: send_custom on a closed session"));
        }
        let header = packet
            .get("$header")
            .and_then(Value::as_str)
            .filter(|header| !header.is_empty())
            .ok_or_else(|| Error::new("aolib: send_custom requires a non-empty string $header"))?;
        match encode_custom(packet, self.mode()) {
            Ok(wire) => {
                (self.config.send)(wire);
                Ok(())
            }
            Err(err) => {
                if let Some(hook) = &self.config.on_encode_error {
                    hook(header, &err, packet);
                }
                Err(err)
            }
        }
    }

    fn mode(&self) -> WireMode {
        if self.json_mode {
            WireMode::Json
        } else {
            WireMode::Fanta
        }
    }

    fn outbound_receiver(&self) -> Receiver {
        match self.role {
            Role::Server => Receiver::Server,
            Role::Client => Receiver::Client,
        }
    }

    fn inbound_receiver(&self) -> Receiver {
        match self.role {
            Role::Server => Receiver::Client,
            Role::Client => Receiver::Server,
        }
    }
}

impl Session {
    /// Registers a typed handler for an inbound generated packet.
    ///
    /// The packet's direction must match this session's inbound direction.
    pub fn on<P, F>(&mut self, handler: F) -> Result<(), Error>
    where
        P: Packet + 'static,
        F: Fn(&P) + Send + Sync + 'static,
    {
        if P::RECEIVER != self.inbound_receiver() {
            return Err(Error::new(self.wrong_direction_on(P::HEADER)));
        }
        let raw: RawHandler = Box::new(move |value: &Value| {
            let packet: P = serde_json::from_value(value.clone()).map_err(|err| {
                Error::new(format!("aolib: handler decode for '{}': {err}", P::HEADER))
            })?;
            handler(&packet);
            Ok(())
        });
        self.handlers.insert(P::HEADER, raw);
        Ok(())
    }

    /// Registers a handler for a registered custom packet.
    pub fn on_custom<F>(&mut self, header: &str, handler: F) -> Result<(), Error>
    where
        F: Fn(&Value) + Send + Sync + 'static,
    {
        if is_spec_header(header) {
            return Err(Error::new(format!(
                "aolib: '{header}' is a spec packet; use on::<...>, with $extras for extra fields"
            )));
        }
        let raw: RawHandler = Box::new(move |value: &Value| {
            handler(value);
            Ok(())
        });
        self.custom_handlers.insert(header.to_string(), raw);
        Ok(())
    }

    /// Feeds one inbound wire frame through the dispatch pipeline.
    ///
    /// Every failure mode routes to exactly one config hook (none by default).
    pub fn receive(&mut self, wire: &str) {
        if self.closed {
            return;
        }
        if !self.config.disable_auto_json && self.role == Role::Client && wire.starts_with('{') {
            self.json_mode = true;
        }

        let header = match read_header(wire) {
            Ok(header) => header,
            Err(err) => {
                self.malformed_frame(&err, wire);
                return;
            }
        };

        match decode_custom(&header, wire) {
            Ok(Some(packet)) => {
                match self.custom_handlers.get(&header) {
                    Some(handler) => {
                        if let Err(err) = handler(&packet) {
                            self.handler_error(&header, &err, &packet);
                        }
                    }
                    None => self.unhandled(&header, &packet),
                }
                return;
            }
            Ok(None) => {}
            Err(err) => {
                self.decode_error(&header, &err, wire);
                return;
            }
        }

        let schema_id = match self.role {
            Role::Server => packets::s2c_schema_id(&header),
            Role::Client => packets::c2s_schema_id(&header),
        };
        // A packet without a FantaCode form is unknown there.
        let schema_id = schema_id.filter(|id| {
            wire.starts_with('{') || !schema::schema(id).is_some_and(|s| is_json_only(&s))
        });
        let Some(schema_id) = schema_id else {
            self.unknown_header(&header, wire);
            return;
        };

        let value = match decode_value(schema_id, wire) {
            Ok(value) => value,
            Err(err) => {
                self.decode_error(&header, &err, wire);
                return;
            }
        };

        if !self.config.disable_auto_json
            && self.role == Role::Server
            && header == "decryptor"
            && value.get("value").and_then(Value::as_str) == Some("JSON")
        {
            self.json_mode = true;
        }

        match self.handlers.get(header.as_str()) {
            Some(handler) => {
                if let Err(err) = handler(&value) {
                    self.handler_error(&header, &err, &value);
                }
            }
            None => self.unhandled(&header, &value),
        }
    }

    fn malformed_frame(&self, err: &Error, wire: &str) {
        if let Some(hook) = &self.config.on_malformed_frame {
            hook(err, wire);
        }
    }

    fn unknown_header(&self, header: &str, wire: &str) {
        if let Some(hook) = &self.config.on_unknown_header {
            hook(header, wire);
        }
    }

    fn decode_error(&self, header: &str, err: &Error, wire: &str) {
        if let Some(hook) = &self.config.on_decode_error {
            hook(header, err, wire);
        }
    }

    fn unhandled(&self, header: &str, packet: &Value) {
        if let Some(hook) = &self.config.on_unhandled {
            hook(header, packet);
        }
    }

    fn handler_error(&self, header: &str, err: &Error, packet: &Value) {
        if let Some(hook) = &self.config.on_handler_error {
            hook(header, err, packet);
        }
    }

    fn wrong_direction_send(&self, header: &str) -> String {
        match self.role {
            Role::Server => format!(
                "aolib: server-session.send.{header}, '{header}' is server -> client; \
                 this session represents the remote server and can only send client -> server packets"
            ),
            Role::Client => format!(
                "aolib: client-session.send.{header}, '{header}' is client -> server; \
                 this session represents a remote client and can only send server -> client packets"
            ),
        }
    }

    fn wrong_direction_on(&self, header: &str) -> String {
        match self.role {
            Role::Server => format!(
                "aolib: server-session.on.{header}, '{header}' is client -> server; \
                 this session represents the remote server and only receives server -> client packets"
            ),
            Role::Client => format!(
                "aolib: client-session.on.{header}, '{header}' is server -> client; \
                 this session represents a remote client and only receives client -> server packets"
            ),
        }
    }
}
