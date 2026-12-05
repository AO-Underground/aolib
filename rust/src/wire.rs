//! Wire modes and FantaCode framing.

/// A wire encoding.
///
/// Every connection starts in [`WireMode::Fanta`]; a session switches its
/// outbound format to JSON on a signal (see [`crate::session`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WireMode {
    /// Positional FantaCode frames: `HEADER#field1#field2#%`.
    Fanta,
    /// JSON envelopes: `{"$header":"HEADER",...}`.
    Json,
}

impl WireMode {
    /// The lowercase name of the mode (`"fanta"` or `"json"`).
    pub fn as_str(self) -> &'static str {
        match self {
            WireMode::Fanta => "fanta",
            WireMode::Json => "json",
        }
    }
}

/// Which side receives a packet on the wire (`x-receiver`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Receiver {
    /// Carried server -> client.
    Client,
    /// Carried client -> server.
    Server,
}

/// Frames positional args as `HEADER#a#b#%` (`HEADER#%` when there are none).
///
/// The trailing `%` is the spec-canonical terminator.
#[allow(dead_code)] // used by the encoder, which lands with the generated types
pub(crate) fn frame_fanta(header: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(header.len() + 4);
    out.push_str(header);
    for arg in args {
        out.push('#');
        out.push_str(arg);
    }
    out.push_str("#%");
    out
}

/// Peels the terminator forms FantaCode senders use.
///
/// Accepts the canonical `HEADER#a#b#%`, plus the legacy `HEADER#a#b#` and
/// `HEADER#a#b` forms.
#[allow(dead_code)] // used by the decoder, which lands with the generated types
pub(crate) fn strip_fanta_terminator(wire: &str) -> &str {
    let mut trimmed = wire;
    if let Some(rest) = trimmed.strip_suffix('%') {
        trimmed = rest;
    }
    if let Some(rest) = trimmed.strip_suffix('#') {
        trimmed = rest;
    }
    trimmed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_with_and_without_args() {
        assert_eq!(frame_fanta("FL", &[]), "FL#%");
        assert_eq!(
            frame_fanta("HI", &["abc".to_string(), "def".to_string()]),
            "HI#abc#def#%"
        );
    }

    #[test]
    fn strips_all_terminator_forms() {
        assert_eq!(strip_fanta_terminator("HI#abc#%"), "HI#abc");
        assert_eq!(strip_fanta_terminator("HI#abc#"), "HI#abc");
        assert_eq!(strip_fanta_terminator("HI#abc"), "HI#abc");
        assert_eq!(strip_fanta_terminator("HI#%"), "HI");
    }
}
