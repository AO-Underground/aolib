# Extending aolib (Rust)

Two ways to carry data the [spec](../spec/README.md) doesn't define: extra
fields on an existing packet, and custom packets with their own header.

## Extra fields on an existing packet

Every generated packet has `pub extras: Extras` (a
`serde_json::Map<String, Value>`), serialized as `$extras`. Put your fields
there to send them, and read them from the same field on receive:

```rust
use serde_json::json;

let mut ms = aolib::packets::MSToClient {
    character: "Phoenix".to_string(),
    emote: "normal".to_string(),
    message: "Objection!".to_string(),
    side: aolib::Side::Def,
    char_id: 1.0,
    ..Default::default()
};
ms.extras.insert("blips".to_string(), json!("male"));

let wire = aolib::encode(&ms, aolib::WireMode::Json)?;
let decoded: aolib::packets::MSToClient = aolib::decode(&wire)?;
let blips = decoded.extras.get("blips").and_then(|value| value.as_str());
```

How they're handled:

- **JSON only.** On the wire they are top-level keys after the schema fields,
  sorted by key. FantaCode drops them on encode and ignores extra trailing
  slots on decode.
- **Decode** puts every key the schema doesn't define into `$extras`.
- **Encode** errors if an `$extras` key names a schema field or starts with
  `$`.
- **Not validated.** Check types yourself; another client may send `"1"`
  where you expect `true`.

## Custom packets

Register a header the spec doesn't have with `register_packet`. Give it a
schema in the spec's packet format and it behaves like a spec packet:

```rust
use serde_json::json;

aolib::register_packet(
    "TT",
    aolib::PacketOptions::schema(json!({
        "type": "object",
        "properties": {
            "title": { "type": "string" },
            "rows": { "type": "array", "items": { "type": "array", "items": { "type": "string" } }, "default": [] }
        },
        "required": ["title"]
    })),
)?;

let packet = json!({
    "$header": "TT",
    "title": "Cross-Examination",
    "rows": [["a", "b"], ["c"]]
});
let fanta = aolib::encode_custom(&packet, aolib::WireMode::Fanta)?;
let decoded = aolib::decode_custom("TT", &fanta)?.expect("registered");
```

On the wire that is `TT#Cross-Examination#a&b#c#%`, or
`{"$header":"TT","title":"Cross-Examination","rows":[["a","b"],["c"]]}`.

How they're handled:

- **With a schema** (`PacketOptions::schema(...)`) the packet is validated,
  gets its defaults, is written in schema order with `$extras`, and has a
  FantaCode form by the
  [walker rules](../spec/README.md#validation-and-wire-format). The schema may
  `$ref` the spec's types, e.g. `"../../types/Side.schema.json"`.
- **Without a schema** (`PacketOptions::json_only()` or
  `PacketOptions::default()`) the JSON is the packet's own fields after
  `$header`, and the packet is JSON-only: `encode_custom` errors in FantaCode
  mode, and FantaCode frames decode to `Ok(None)`.
- **`FantaForm`/`JsonForm` override** a form for wire shapes the rules don't
  cover. A schema still validates the packet.

```rust
use serde_json::{Map, Value};

aolib::register_packet(
    "MY",
    aolib::PacketOptions {
        schema: None,
        fanta: Some(aolib::FantaForm {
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
        json: None,
    },
)?;
```

- **Spec headers are rejected.** Add fields to those with `extras` instead.
- **The registry is global.** Register at startup, before sessions receive
  traffic.
- **`Session::on_custom`** throws for a spec header; use `Session::on::<P>` for
  those.
- **JSON-only means JSON-only.** Guard with `Session::json_mode` or capability
  negotiation before calling `send_custom`.

## Further reading

- [CUSTOM_PACKETS.md](../CUSTOM_PACKETS.md): the cross-binding guide, wire
  safety, and capability negotiation.
- [spec/README.md](../spec/README.md): the wire format, validation, and
  FantaCode walker rules.
