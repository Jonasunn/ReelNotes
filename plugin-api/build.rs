//! FINGERPRINT: what must be identical in ReelNotes and a tab plugin for the plugin to be
//! drawn inside ReelNotes' window: this API's version, the compiler, the target, whether
//! debug assertions are on, and this crate's pinned dependencies (Cargo.toml pins the UI
//! library and everything its shared types are made of to exact versions, so both sides
//! resolve the same ones).

/// FNV-1a: a short, stable hash (no dependencies).
fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn main() {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let version = std::process::Command::new(&rustc)
        .arg("--version")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".into());
    let target = std::env::var("TARGET").unwrap_or_default();
    let debug = std::env::var_os("CARGO_CFG_DEBUG_ASSERTIONS").is_some();
    // the pinned dependencies (lines after [dependencies], without comments or spacing)
    let manifest = std::fs::read_to_string(std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join("Cargo.toml")).unwrap_or_default();
    let pins: String = manifest
        .split("[dependencies]")
        .nth(1)
        .unwrap_or("")
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").chars().filter(|c| !c.is_whitespace()).collect::<String>())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    // the shared code itself (the Plugin and Host traits): a change there must not pass for the same
    let code = std::fs::read_to_string(std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join("src").join("lib.rs")).unwrap_or_default();
    let code: String = code.chars().filter(|c| *c != '\r').collect();
    let api = std::env::var("CARGO_PKG_VERSION_MAJOR").unwrap_or_default();
    let fp = format!("api={api};{version};target={target};debug_assertions={debug};pins={:016x};code={:016x}", fnv(&pins), fnv(&code));
    println!("cargo:rustc-env=RN_PLUGIN_FINGERPRINT={fp}");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=src/lib.rs");
    println!("cargo:rerun-if-changed=build.rs");
}
