# aolib

The Attorney Online 2 protocol: one authoritative definition, and several
implementations of it that are tested to agree on the wire.

`spec/` is the source of truth. It defines every packet as a JSON Schema
(draft-07) alongside the behavior and wire-format rules (the positional
FantaCode form, the JSON envelope, the `char.ini` asset grammar, and custom
codecs). The language bindings never hand-write packet types: each generates
them from `spec/`, so the schema is the one place the protocol changes.

## Bindings

| Language | Install | Registry | Source |
|---|---|---|---|
| Go | `go get github.com/AO-Underground/aolib/go/v2` | [pkg.go.dev](https://pkg.go.dev/github.com/AO-Underground/aolib/go/v2) | [`go/`](go/README.md) |
| TypeScript | `bun add aolib-ts` or `npm install aolib-ts` | [npm](https://www.npmjs.com/package/aolib-ts) | [`ts/`](ts/README.md) |
| Rust | `cargo add aolib` | [crates.io](https://crates.io/crates/aolib) · [docs.rs](https://docs.rs/aolib) | [`rust/`](rust/README.md) |
| Python | `pip install aolib` | [PyPI](https://pypi.org/project/aolib/) | [`python/`](python/README.md) |
| C++ | CMake (`FetchContent`, `find_package`) | source only | [`cpp/`](cpp/README.md) |
| C++ with Qt | CMake (`add_subdirectory`, `find_package`) | source only | [`qt/`](qt/README.md) |

## Layout

- `spec/`: the protocol itself: packet, type, and asset schemas plus the
  behavior docs. Start at `spec/README.md`.
- `conformance/`: language-neutral interop vectors every binding must satisfy.

## Staying in sync

Two guards run in CI (`.github/workflows/ci.yml`) on every push:

- **codegen determinism**: each binding's committed generated code must equal a
  fresh generation from `spec/`, so an implementation cannot silently drift from
  the protocol.
- **conformance**: each binding decodes and re-encodes the shared `conformance/`
  vectors and must produce identical bytes, so the implementations actually
  interoperate rather than merely resembling each other.

A binding also proves its dispatch set matches `spec/` exactly, and each lib's
own suite covers its encode/decode.

## Adding an implementation

Generate types and codecs from `spec/`, wire up the same two guards, and make it
pass the `conformance/` vectors. Nonstandard, server-specific packets are not
part of the protocol here; a binding facilitates them through its own custom
codec facility rather than adding them to `spec/`.

## Releasing

`spec/`, `ts/` (npm `aolib-ts`), `go/` (Go module), `rust/` (crate `aolib`),
`python/` (PyPI `aolib`), `cpp/` and `qt/` share one version. From a clean `main`
that matches `origin/main`:

```sh
./release.sh X.Y.Z
```

This sets the version in every binding (moving the Go module to `/vN` on a major
bump), runs every CI check, commits, and tags `vX.Y.Z` and `go/vX.Y.Z` locally,
then prints the push and publish commands.

Publishing the GitHub release for `vX.Y.Z` triggers two workflows, both of which
skip versions that are already on the registry and can also be run manually from
the Actions tab:

- `.github/workflows/publish-crates.yml` publishes the Rust crate to crates.io
  (using the repository's `CARGO_REGISTRY_TOKEN` secret).
- `.github/workflows/publish-pypi.yml` publishes the Python package to PyPI
  through trusted publishing (OIDC, from the repository's `pypi` environment).

`aolib-ts` is still published by hand with `npm publish` from `ts/`.
