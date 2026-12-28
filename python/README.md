# aolib (Python)

[![PyPI](https://img.shields.io/pypi/v/aolib.svg)](https://pypi.org/project/aolib/)

The Attorney Online 2 protocol in Python, the Python counterpart to
[`aolib-ts`](https://github.com/AO-Underground/aolib/tree/main/ts),
[`aolib-go`](https://github.com/AO-Underground/aolib/tree/main/go) and the Rust
crate `aolib`, generated from the canonical
[`spec/`](https://github.com/AO-Underground/aolib/tree/main/spec) schemas so the
libraries stay in lockstep.

It decodes and encodes AO2 packets in both wire forms:

- **FantaCode**: the classic `#`-delimited positional format. Enums carry their
  legacy integer (via `x-wire-ints`).
- **JSON**: the meta envelope: named fields plus a `$header` const. Enums are
  their string values (`"shown"`, `"def"`), `offset` is an `{x, y}` object.

`aolib` models only the canonical meta protocol. Nonstandard behavior
(server extensions, extra packets) is not baked in; servers layer it on
themselves via `register_packet` / `send_custom` / `on_custom`.

## Install

```sh
pip install aolib
```

Requires Python 3.9+; [`jsonschema`](https://pypi.org/project/jsonschema/) comes
with it. To work on the library itself:

```sh
pip install -e ".[test]"
```

## Overview

Packets are plain dicts (JSON-shaped). The generated `str, Enum` enums and
`TypedDict` aliases give the typed surface; `Side.def_` compares equal to the
string `"def"` (Python's `def` keyword needs the trailing underscore).

```python
import aolib

# Sessions are named for the remote party.
server = aolib.server(aolib.SessionConfig(send=lambda wire: sock.send(wire)))
client = aolib.client(aolib.SessionConfig(send=lambda wire: conn.send(wire)))

client.send.MS({"character": "Phoenix", "emote": "normal", "message": "Objection!",
                "side": "def", "char_id": 1})
server.on.MS(lambda p: print(p["message"]))
```

The low-level wire primitives live under `aolib.wire`:

```python
from aolib import wire

frame = wire.encode(wire.c2s_schemas["MS"], {...}, "fanta")
packet = wire.decode(wire.c2s_schemas["MS"], frame)
header = wire.read_header(frame)
```

Enums are `str, Enum`; shared object types (`Offset`, `Effect`, `MusicEffects`)
are `TypedDict` aliases. A position (`side`) is any text; the `Side` members are the
known ones. A field that is neither required nor defaulted (`position` of `BN`;
`custom_shout`, `blip_name` and `slide` of `MS`) is missing from the dict when the
packet leaves it out, which is not the same as empty. The packet `TypedDict`s and the `c2s`/`s2c` direction
maps live under `aolib.packets`.

An MS to the client with fewer than 15 fields is refused. In the same MS, an
unknown number in an enum field, a yes/no slot other than `1` and a number that is
none read as AO2-Client treats them (`x-fanta-unknown` in the spec); only a
`char_id` that is no number is refused.

`GP` has no FantaCode form: encoding it as FantaCode raises, and a session reports a
FantaCode frame with its header as unknown.

`aolib.split_player_mark(frame)` splits Akashi's `@<player>#` mark off a FantaCode or
JSON frame and returns `(player, packet)`, with `None` as the player of an unmarked
frame. `aolib.add_player_mark(player, packet)` puts one in front.

## Sessions

The unit of work is a **session**: one logical connection with its own wire
mode, handler registrations, and state, named for the **remote** party:

- `aolib.server(config)` — for **client** code; represents the remote
  **server**. `send.<X>` ships client→server packets; `on.<X>` registers
  handlers for server→client packets.
- `aolib.client(config)` — for **server** code; represents one remote
  **client**. `send.<X>` ships server→client packets; `on.<X>` registers
  handlers for client→server packets.

The wire header is the attribute (`send.MS`, `on.CH`), exactly like `aolib-ts`.
Wrong-direction calls raise. Every packet is validated against its `spec/`
schema on encode and decode, failing with a `ValidationError`. `receive` never
raises; failures route to `SessionConfig` hooks (`on_malformed_frame`,
`on_unknown_header`, `on_decode_error`, `on_unhandled`, `on_handler_error`).
Inbound frames are decoded in either format. Outbound starts as FantaCode and
switches to JSON on its own: a `server()` session on `decryptor#JSON`, a
`client()` session on the first frame that starts with `{`. Set
`disable_auto_json` to leave it to `set_json_mode`.

```python
client = aolib.client(aolib.SessionConfig(send=lambda wire: conn.send(wire)))

client.send.decryptor({"value": "JSON"})  # advertise JSON support
client.on.HI(lambda _: client.send.ID({"player_id": 1, "software": "my-server", "version": "1.0"}))

server = aolib.server(aolib.SessionConfig(send=lambda wire: ws.send(wire)))
server.on.ID(lambda p: print(p["player_id"]))
```

## Extending

Extra fields on spec packets (`$extras`) and custom packets
(`register_packet`): see
[EXTENDING.md](https://github.com/AO-Underground/aolib/blob/main/python/EXTENDING.md),
and
[CUSTOM_PACKETS.md](https://github.com/AO-Underground/aolib/blob/main/python/CUSTOM_PACKETS.md)
for the full "extend the wire without touching the spec" guide.

## Example

[`examples/courtroom`](https://github.com/AO-Underground/aolib/tree/main/python/examples/courtroom)
runs the full AO2 join handshake between a server and a JSON and a FantaCode
client over an in-memory network:

```sh
python -m examples.courtroom.main
```

## Codegen

The enums, shared types, inlined schemas, and direction maps are regenerated
from the `spec` schemas (the single source of truth) by `scripts/codegen.py`:

```sh
python scripts/codegen.py
```

Generated files under `aolib/generated/` are committed and must equal a fresh
generation from `spec/` (guarded in CI).

## License

MIT, matching the rest of the `aolib` family. See
[`ts/LICENSE`](https://github.com/AO-Underground/aolib/blob/main/ts/LICENSE).
