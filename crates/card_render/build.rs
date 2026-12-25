//! Rebuilds the crate when the default template changes: it is built into
//! the binary (`include_dir!`), which doesn't tell Cargo about new files.
//!
//! Also hashes the default template's files here, once per build, into
//! `$OUT_DIR/builtin_hash.rs` (`template::files`' `BUILTIN_HASH`): hashing
//! its 60-odd MB at run time took 40–90 ms on the thread that first drew a
//! card, the main thread when the app opens a set with a card tab.

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=template-default");
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo")).join("template-default");
    let mut files = Vec::new();
    walk(&root, &root, &mut files);
    // As `template::builtin_files` lists them: `/`-separated paths in the
    // template (as `include_dir!` names them), sorted as paths.
    files.sort_by(|a, b| Path::new(&a.0).cmp(Path::new(&b.0)));
    let mut hasher = blake3::Hasher::new();
    for (rel, path) in files {
        let bytes = std::fs::read(&path).unwrap_or_else(|err| panic!("can't read {}: {err}", path.display()));
        hasher.update(rel.as_bytes());
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("set by cargo")).join("builtin_hash.rs");
    let bytes: Vec<String> = hasher.finalize().as_bytes().iter().map(|byte| format!("{byte:#04x}")).collect();
    std::fs::write(out, format!("[{}]\n", bytes.join(", "))).expect("can't write builtin_hash.rs");
}

/// Every file under `dir` (hidden ones too, as `include_dir!` takes them):
/// its `/`-separated path under `root`, and its path.
fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|err| panic!("can't read {}: {err}", dir.display()));
    for entry in entries {
        let path = entry.expect("a folder entry").path();
        if path.is_dir() {
            walk(root, &path, out);
        } else if path.is_file() {
            let rel = path.strip_prefix(root).expect("under the root").to_string_lossy().replace('\\', "/");
            out.push((rel, path));
        }
    }
}
