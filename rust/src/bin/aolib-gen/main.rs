//! Codegen: reads `spec/` and emits `src/generated/*.rs`.
//!
//! Inputs:
//! - `spec/packets/schemas/<Name>.schema.json`, one per packet
//! - `spec/types/<Name>.schema.json`, shared enums and object types
//!
//! Outputs (committed, LF-only):
//! - `enums.rs`: one string enum per `types/` schema carrying `enum`
//! - `types.rs`: shared object structs (`Offset`, `Effect`, `MusicEffects`)
//! - `schemas.rs`: every schema embedded as a raw JSON string, keyed by `$id`
//! - `packets.rs`: one struct per packet, `Default` from schema defaults,
//!   the `Packet` trait impls, and the header-keyed direction tables
//!
//! Direction maps are derived from each packet's `x-receiver` plus `$header`
//! const, with no sidecar registry.
//!
//! Run via `cargo run --bin aolib-gen -- -meta ../spec -out src/generated`.

mod emit;
mod load;
mod render;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    if let Err(err) = run() {
        eprintln!("aolib-gen: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut meta = PathBuf::from("../spec");
    let mut out = PathBuf::from("src/generated");

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-meta" => meta = PathBuf::from(args.next().ok_or("-meta needs a value")?),
            "-out" => out = PathBuf::from(args.next().ok_or("-out needs a value")?),
            other => {
                return Err(format!(
                    "unknown argument '{other}' (usage: aolib-gen [-meta DIR] [-out DIR])"
                )
                .into())
            }
        }
    }

    let spec = load::load(&meta)?;
    let files = emit::emit(&spec);

    fs::create_dir_all(&out)?;
    for (name, content) in &files {
        write(&out.join(name), content)?;
    }

    println!(
        "Wrote {} ({} enums, {} types, {} packets)",
        out.display(),
        spec.enums.len(),
        spec.types.len(),
        spec.packets.len()
    );
    Ok(())
}

fn write(path: &Path, content: &str) -> Result<(), Box<dyn Error>> {
    let mut content = content.replace("\r\n", "\n");
    while content.ends_with("\n\n") {
        content.truncate(content.len() - 1);
    }
    if !content.ends_with('\n') {
        content.push('\n');
    }
    fs::write(path, content)?;
    Ok(())
}
