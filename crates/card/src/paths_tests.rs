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

/// `Path::canonicalize` gives `\\?\C:\…` on Windows, which git refuses
/// ("cannot mkdir") and which equals no path the app holds. Paths are
/// resolved with [`crate::platform::canonical`]; one that never leaves the
/// line says so with `// verbatim-ok: <reason>` in it or on the line above.
#[test]
fn paths_are_resolved_by_platform_canonical() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(crates).unwrap().flatten() {
        rust_sources(&entry.path().join("src"), &mut files);
    }
    files.sort();
    assert!(files.len() > 100, "found only {} sources under {}", files.len(), crates.display());
    let call = concat!("canonicalize", "(");
    let mut found = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        let mut above = "";
        for (i, line) in text.lines().enumerate() {
            let ok = line.contains("verbatim-ok") || above.contains("verbatim-ok");
            if line.contains(call) && !line.trim_start().starts_with("//") && !ok {
                found.push(format!("{}:{}: {}", file.display(), i + 1, line.trim()));
            }
            above = line;
        }
    }
    assert!(found.is_empty(), "use card::platform::canonical:\n{}", found.join("\n"));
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

/// A path refused only for a part named like a Windows device says which
/// part: it is in the set, but can't be a file on Windows.
#[test]
fn a_device_name_is_told_apart_from_a_path_out_of_the_set() {
    assert_eq!(device_part("card art/aux.png"), Some("aux.png"));
    assert_eq!(device_part("Con/bear.png"), Some("Con"));
    assert_eq!(device_part("../aux.png"), None, "outside the set as well");
    assert_eq!(device_part("card art/bear.png"), None);
}

/// A card, keyword, lore page or art style named exactly like a Windows
/// device gets a file name that isn't one: New Card, rename and the
/// agent's new card all name a card's file by [`crate::project::slug`].
#[test]
fn a_name_like_a_windows_device_never_names_a_file_so() {
    for name in ["Aux", "Con", "Nul", "Prn", "COM1", "lpt9"] {
        let card = crate::project::slug(name);
        assert!(!crate::platform::is_device_name(&card), "{name} → {card}");
        assert_eq!(card, format!("{}_card", name.to_lowercase()));
    }
    assert_eq!(crate::keywords::files::slug("Con"), "con-keyword");
    assert_eq!(crate::lore::page_slug("Aux"), "aux-page");
    assert_eq!(crate::art_styles::slug("Nul"), "nul-style");
    assert_eq!(crate::project::slug("Aux Wing"), "aux_wing", "a name only partly a device's stays");

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\n").unwrap();
    let made = crate::project::create_card_in(root, "", &crate::Card::named("Nul")).unwrap();
    assert_eq!(made.file_name().unwrap(), "nul_card.toml");
    let renamed = crate::rename::target(root, &made, "Prn").unwrap();
    assert_eq!(renamed.file_name().unwrap(), "prn_card.toml");
}
