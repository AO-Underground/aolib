# Conformance vectors

Language-neutral interop vectors shared by every `aolib-*` binding. Each vector
pins one packet's canonical wire bytes in both formats:

```
{ "id", "header", "receiver", "fanta": "HEADER#...#%", "json": { "$header": ..., ... } }
```

Each binding has a test (`go/conformance_test.go`,
`ts/tests/conformance.test.ts`, `rust/tests/conformance.rs`) that, per vector,
decodes both wire forms, asserts they yield the same packet, and re-encodes to
each form checking it matches the pinned bytes exactly (JSON in the spec's key
order). Because every binding validates against the
same vectors, passing them means the bindings emit and accept identical wire
data: they interoperate.

A packet marked `x-json-only` has `"fanta": null`: a binding checks only its JSON
form, and that encoding it in FantaCode is an error.

The vectors are the reviewed oracle, not a dump of one binding's output; keep
them spec-correct.

## Coverage

Every packet schema, in each direction, has at least one vector. Strings carry
`#`/`&`/`%`/`$` wherever a field allows them, so escaping is checked
everywhere.

## Extended vectors

`extended.json` has the same form as `vectors.json` and pins spec rules the Go
and C++ bindings implement before the others: free-text positions
(`x-known-values`) and optional properties (`BN` without a position).

## Lenient decoding

`lenient.json` holds malformed packets real servers send (a missing trailing
field, blank numbers). They can't round-trip, so each binding only checks that
the fanta form decodes to the same packet as the JSON form.
