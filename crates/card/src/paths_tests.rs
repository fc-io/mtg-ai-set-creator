use super::*;
use std::path::PathBuf;

#[test]
fn rel_uses_forward_slashes() {
    let root = Path::new("set");
    let path = root.join("card").join("parts").join("bolt.toml");
    assert_eq!(rel(root, &path), "card/parts/bolt.toml");
    assert_eq!(try_rel(root, &path).as_deref(), Some("card/parts/bolt.toml"));
    assert_eq!(try_rel(Path::new("other"), &path), None);
    assert_eq!(rel(Path::new("other"), Path::new("x")), "x");
    assert_eq!(slashed(Path::new(r"card\bolt.toml")), "card/bolt.toml");
}

/// The statement starting at `lines[start]`: up to the line ending it (a
/// `;`, or a block opening or closing), at most 8 lines.
fn statement(lines: &[&str], start: usize) -> String {
    let mut text = String::new();
    for line in lines.iter().skip(start).take(8) {
        text.push_str(line);
        text.push('\n');
        let line = line.trim_end();
        if line.contains(';') || line.ends_with('{') || line.ends_with('}') {
            break;
        }
    }
    text
}

fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// Set-relative paths made with `strip_prefix(..)` and shown with
/// `.display()` or `.to_string_lossy()` get `\` on Windows, which broke
/// history messages, commands and the agent's reviews there more than once.
/// They go through [`rel`] (or keep a `replace('\\', "/")`); a path that
/// really is a filesystem path to show as is says so with
/// `// slash-ok: <reason>` in the statement or on the line above.
#[test]
fn set_relative_paths_use_paths_rel() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(crates).unwrap().flatten() {
        rust_sources(&entry.path().join("src"), &mut files);
    }
    files.sort();
    assert!(files.len() > 100, "found only {} sources under {}", files.len(), crates.display());
    let mut found = Vec::new();
    for file in &files {
        let name = file.file_name().unwrap().to_string_lossy();
        if name.ends_with("_tests.rs") || name == "tests.rs" {
            continue;
        }
        let text = std::fs::read_to_string(file).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if !line.contains("strip_prefix(") || line.trim_start().starts_with("//") {
                continue;
            }
            let stmt = statement(&lines, i);
            let shown = stmt.contains(".display()") || stmt.contains(".to_string_lossy()");
            let above = i.checked_sub(1).map(|j| lines[j]).unwrap_or("");
            let ok = stmt.contains(r"replace('\\'") || stmt.contains("slash-ok") || above.contains("slash-ok");
            if shown && !ok {
                let file = file.strip_prefix(crates).unwrap_or(file).display(); // slash-ok: a test failure message
                found.push(format!("crates/{file}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "set-relative paths shown with \\ on Windows; use card::paths::rel (or `// slash-ok: <reason>`):\n{}",
        found.join("\n")
    );
}

#[test]
fn a_path_a_set_names_is_inside_only_when_it_cant_leave() {
    for inside in ["card art/bear.png", "./symbol.svg", "a/b/c.svg", "a..b.png", ".hidden/x"] {
        assert!(is_inside(inside), "{inside}");
    }
    for leaves in ["", " ", ".", "..", "../x.png", "a/../../x", "/etc/passwd", "a/../b", "a/\0b"] {
        assert!(!is_inside(leaves), "{leaves}");
    }
    // Windows' forms, judged so on every platform: a set made on a Mac is
    // opened on Windows, so a macOS run covers them too.
    for leaves in [
        "C:/x.png",
        "C:x.png",
        r"\\server\share\x.png",
        r"\\?\C:\x.png",
        r"..\x.png",
        r"\x.png",
        r"card art/..\..\Users\me\.ssh\id_ed25519",
        r"card art\..\..\x.png",
        "card art/.. /x.png",
        "card art/... /x.png",
        "x.png:stream",
        "card art/COM1.png",
        "card art/nul",
        "Aux.svg",
        "lpt9.toml",
    ] {
        assert!(!is_inside(leaves), "{leaves}");
    }
}
