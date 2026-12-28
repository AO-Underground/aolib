# aolib (Rust)

[![crates.io](https://img.shields.io/crates/v/aolib.svg)](https://crates.io/crates/aolib)
[![docs.rs](https://img.shields.io/docsrs/aolib)](https://docs.rs/aolib)

The Attorney Online 2 wire protocol, generated from the canonical
[`spec/`](../spec/README.md). This crate owns every packet schema, both wire
formats (FantaCode and the JSON envelope), encode/decode, schema validation
and defaults, custom packets, the session layer, and the char.ini parser.

The crate is generated from the same schemas as `aolib-go` and `aolib-ts`, and
is tested against the same [`conformance/`](../conformance/README.md) vectors,
so all bindings emit and accept identical wire data.

## Requirements

- Rust 1.75 or newer.
- No runtime I/O or unsafe code: the crate is transport-agnostic and
  `#![forbid(unsafe_code)]`.

## Using it

Install from crates.io:

```sh
cargo add aolib
```

or in `Cargo.toml`:

```toml
[dependencies]
aolib = "2.6.6"
```

To track unreleased `main`, point Cargo at the repository:

```toml
[dependencies]
aolib = { git = "https://github.com/AO-Underground/aolib", package = "aolib" }
```

or at a local checkout:

```toml
[dependencies]
aolib = { path = "../aolib/rust" }
```

### Typed packets

`spec/` generates one struct per packet (`MSToClient`, `HPToServer`, ...), one
enum per shared enum (`Side`, `EmoteModifier`, ...), and the shared object
types (`Offset`, `Effect`, `MusicEffects`). Packets implement `Default` from
the spec's defaults, so only the required fields need to be set.

```rust
use aolib::{packets::MSToClient, Side, WireMode};

let packet: MSToClient = aolib::decode(
    "MS#1##Phoenix#normal#Gotcha!#pro##0#2#0#0#0#0#0#2#Nick#-1###0&0#0&0#0#0#0#0####0#realization|custom|realize.wav#%",
)?;
assert_eq!(packet.message, "Gotcha!");

let fanta = aolib::encode(&packet, WireMode::Fanta)?;
let json = aolib::encode(&packet, WireMode::Json)?;
```

A position (`Side`) is any text: the known ones are variants, and `Side::from(text)`
keeps others in `Side::Other`, so `Side` is not `Copy`. A field that is neither
required nor defaulted (`position` of `BN`; `custom_shout`, `blip_name` and `slide`
of `MS`) is an `Option`, `None` when the packet leaves it out.

An MS to the client with fewer than 15 fields is refused. In the same MS, an
unknown number in an enum field, a yes/no slot other than `1` and a number that is
none read as AO2-Client treats them (`x-fanta-unknown` in the spec); only a
`char_id` that is no number is refused.

`GP` has no FantaCode form: encoding it as FantaCode is an error, and a session
reports a FantaCode frame with its header as unknown.

`split_player_mark(frame)` splits Akashi's `@<player>#` mark off a FantaCode or JSON
frame, and `add_player_mark(player, packet)` puts one in front.

The untyped surface is available when a packet type is not known at compile
time:

```rust
let schema_id = aolib::packets::s2c_schema_id("MS").expect("MS schema");
let value = aolib::decode_value(schema_id, "MS#...")?;
let wire = aolib::encode_value(schema_id, &value, WireMode::Fanta)?;
```

Both formats are auto-detected on decode (`{` means JSON, anything else means
FantaCode). `encode(..., WireMode::Json)` writes keys in spec order:
`$header`, schema fields (nested objects too), then `$extras` sorted by key.

### Sessions

A session is named for the **remote** party. `Session::server(...)` represents
the remote server (client-side code): it sends client-to-server packets and
handlers receive server-to-client packets. `Session::client(...)` is the
inverse (server-side code).

```rust
use std::sync::{Arc, Mutex};

use aolib::{packets::{HI, MSToClient}, Session, SessionConfig};

let sent = Arc::new(Mutex::new(Vec::<String>::new()));
let sink = Arc::clone(&sent);
let mut session = Session::server(SessionConfig::new(move |wire| {
    sink.lock().unwrap().push(wire);
}));

session.on::<MSToClient, _>(|packet| {
    println!("{}: {}", packet.character, packet.message);
})?;

session.send(&HI {
    hdid: "example".to_string(),
    ..Default::default()
})?;
```

- Direction is checked: a `send` or `on` for the wrong direction returns an
  error (the concrete packet type selects the direction at compile time).
- Wire mode is per session and starts at FantaCode. By default a
  `Session::server` switches outbound to JSON on `decryptor#JSON`, and a
  `Session::client` on the first inbound `{` frame. Set
  `disable_auto_json` or call `set_json_mode` to control it.
- Inbound frames are decoded by their first byte in either mode.
- Every failure mode routes to one optional [`SessionConfig`] hook:
  `on_malformed_frame`, `on_unknown_header`, `on_decode_error`,
  `on_encode_error`, `on_unhandled`, `on_handler_error`. Hooks are unset by
  default.

### Runtime validation

Encode and decode validate against the embedded schema and fill `default`
values first, matching the Ajv/`useDefaults` setup the other bindings use.
Decoding also accepts the lenient forms real servers send (a missing trailing
field, blank numbers); see [`conformance/lenient.json`](../conformance/lenient.json).

The validator implements the draft-07 subset the spec uses: `type` (including
type arrays), `enum`, `const`, `required`, `properties`,
`additionalProperties: false`, `items`, `minLength`, `minimum`, `maximum`,
`if`/`then`/`else`, and `$ref` with sibling-keyword override. The project's
`x-*` keywords are interpreted by the wire walker, not the validator.

Keys a schema does not define are collected into `$extras` on decode and
written back (sorted) after the schema fields on JSON encode. FantaCode never
carries extras, and an `$extras` key that names a schema field or starts with
`$` is an encode error.

### Custom packets

Headers the spec does not define are registered at runtime; see
[EXTENDING.md](./EXTENDING.md) and the cross-binding
[CUSTOM_PACKETS.md](../CUSTOM_PACKETS.md).

```rust
use aolib::{encode_custom, register_packet, PacketOptions, WireMode};

register_packet(
    "TT",
    PacketOptions::schema(serde_json::json!({
        "type": "object",
        "properties": {
            "title": { "type": "string" },
            "rows": { "type": "array", "items": { "type": "array", "items": { "type": "string" } }, "default": [] }
        },
        "required": ["title"]
    })),
)?;

let packet = serde_json::json!({
    "$header": "TT",
    "title": "Cross-Examination",
    "rows": [["a", "b"], ["c"]]
});
let wire = encode_custom(&packet, WireMode::Fanta)?; // TT#Cross-Examination#a&b#c#%
```

### char.ini

```rust
let ini = aolib::parse_char_ini(text)?;
println!("{} ({} emotes)", ini.options.name, ini.emotes.len());
```

`parse_char_ini` normalizes the `[emote <name>]` block format and the legacy
`[emotions]`/`[soundn]`/`[soundt]` banks to one typed emote list. Tick helpers
(`ms_to_ticks`, `ticks_to_ms`, `TICK_MS`) cover `[soundt]` and `sfx_delay`.

## Layout

- `src/generated/`: committed codegen output (`enums`, `types`, `packets`,
  `schemas`), produced from `spec/`.
- `src/fanta.rs`: the FantaCode walker and escaping helpers.
- `src/schema.rs`: embedded schema registry, `$ref` resolution, defaults,
  validation, and schema-ordered JSON output.
- `src/custom.rs`: custom packet registration and both override forms.
- `src/session.rs`: the role-typed session and dispatch pipeline.
- `src/charini.rs`, `src/ticks.rs`: asset parsing and tick helpers.
- `src/bin/aolib-gen/`: the codegen tool.

## Development

```sh
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Regenerate the committed sources after changing `spec/`:

```sh
cargo run --bin aolib-gen -- -meta ../spec -out src/generated
cargo fmt --all
```

CI runs the same checks plus a determinism guard: regenerating from `spec/`,
formatting, and diffing must leave the tree unchanged. The conformance tests
decode both wire forms for every shared vector, assert they match, and
re-encode to the pinned bytes; the coverage test proves the generated dispatch
tables equal the packet schemas in `spec/` exactly.

### Publishing

Publishing the GitHub release for a `vX.Y.Z` tag triggers
[`.github/workflows/publish-crates.yml`](../.github/workflows/publish-crates.yml),
which publishes the crate to crates.io unless that version is already there.
For a local publish from a tagged, clean checkout:

```sh
cargo login   # once per machine
cargo publish
```

crates.io versions are immutable: if a release is wrong, yank it
(`cargo yank --version X.Y.Z`) and publish the next version.

## License

MIT

