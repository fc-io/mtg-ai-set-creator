use super::*;
use crate::archive::Archive;
use crate::project::SET_FILE;

const SET: &str = "# The set\nname = \"Old\"\nsymbol = \"symbol.svg\"   # MSE's\ncode = \"OLD\"\n";

fn set_with(text: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(SET_FILE), text).unwrap();
    for (rel, body) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    dir
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

#[test]
fn a_root_symbol_moves_into_the_template() {
    let dir = set_with(SET, &[("symbol.svg", "<svg>set</svg>")]);
    let root = dir.path();
    assert!(needs_migration(root));
    assert_eq!(migrate(root).unwrap(), Some(Migrated::Moved("symbol.svg".into())));
    assert!(!needs_migration(root));
    assert!(!root.join("symbol.svg").exists());
    assert_eq!(read(root, TEMPLATE_SYMBOL), "<svg>set</svg>");
    // Only the line went; the rest, comments too, as it was.
    assert_eq!(read(root, SET_FILE), "# The set\nname = \"Old\"\ncode = \"OLD\"\n");
    assert_eq!(migrate(root).unwrap(), None);
}

#[test]
fn a_different_template_symbol_goes_to_the_archive() {
    let dir = set_with(SET, &[("symbol.svg", "<svg>set</svg>"), (TEMPLATE_SYMBOL, "<svg>template</svg>")]);
    let root = dir.path();
    assert_eq!(migrate(root).unwrap(), Some(Migrated::Replaced("symbol.svg".into())));
    assert_eq!(read(root, TEMPLATE_SYMBOL), "<svg>set</svg>");
    let archive = Archive::new(root);
    let entries = archive.list();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].original, TEMPLATE_SYMBOL);
    assert_eq!(std::fs::read_to_string(archive.file_path(&entries[0])).unwrap(), "<svg>template</svg>");
}

#[test]
fn the_same_template_symbol_stays_and_the_copy_is_archived() {
    let dir = set_with(SET, &[("symbol.svg", "<svg>same</svg>"), (TEMPLATE_SYMBOL, "<svg>same</svg>")]);
    let root = dir.path();
    assert_eq!(migrate(root).unwrap(), Some(Migrated::Same("symbol.svg".into())));
    assert!(!root.join("symbol.svg").exists());
    assert_eq!(read(root, TEMPLATE_SYMBOL), "<svg>same</svg>");
    assert_eq!(Archive::new(root).list()[0].original, "symbol.svg");
}

#[test]
fn naming_the_template_symbol_only_drops_the_line() {
    let text = format!("name = \"A\"\nsymbol = \"{TEMPLATE_SYMBOL}\"\n");
    let dir = set_with(&text, &[(TEMPLATE_SYMBOL, "<svg/>")]);
    assert_eq!(migrate(dir.path()).unwrap(), Some(Migrated::Line));
    assert_eq!(read(dir.path(), SET_FILE), "name = \"A\"\n");
}

#[test]
fn overrides_in_folders_and_missing_files_stay() {
    for (text, files) in [
        ("symbol = \"symbols/alt.svg\"\n", &[("symbols/alt.svg", "<svg/>")][..]),
        ("symbol = \"gone.svg\"\n", &[][..]),
        ("symbol = \"logo.png\"\n", &[("logo.png", "png")][..]),
    ] {
        let dir = set_with(text, files);
        assert!(!needs_migration(dir.path()), "{text}");
        assert_eq!(migrate(dir.path()).unwrap(), None);
        assert_eq!(read(dir.path(), SET_FILE), text);
    }
}

#[test]
fn resolves_set_toml_over_the_template() {
    let dir = set_with("name = \"A\"\n", &[]);
    let root = dir.path();
    let set = |text: &str| crate::SetMeta::from_toml(text).unwrap();
    assert_eq!(resolved(root, &set("name = \"A\"\n")), None);
    std::fs::create_dir_all(root.join("template/set-symbol")).unwrap();
    std::fs::write(root.join(TEMPLATE_SYMBOL), "<svg/>").unwrap();
    assert_eq!(resolved(root, &set("name = \"A\"\n")).as_deref(), Some(TEMPLATE_SYMBOL));
    let over = set("symbol = \"symbols/alt.svg\"\n");
    assert_eq!(resolved(root, &over).as_deref(), Some("symbols/alt.svg"));
}
