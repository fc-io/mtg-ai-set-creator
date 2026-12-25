//! What each row of the file tree shows for its file: the icon (cards,
//! keywords, other settings, pages, images, folders) and the "+" of the
//! folders that have one ([`super::file_tree::Plus`]).

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, VisualTestContext};

use super::tests::workspace;

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

/// Whether a row's element has the debug selector `selector`.
fn has(selector: String, cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(Box::leak(selector.into_boxed_str())).is_some()
}

const ICONS: [&str; 6] = ["▤", "✦", "⚙", "¶", "◩", "·"];
const PLUSES: [&str; 6] = [
    "tree-new-card",
    "tree-new-lore",
    "tree-new-lore-in",
    "tree-new-creature-type",
    "tree-new-keyword",
    "tree-new-art-style",
];

/// The icon of `name`'s row, if one is drawn.
fn icon(name: &str, cx: &mut VisualTestContext) -> Option<&'static str> {
    ["▾", "▸"].into_iter().chain(ICONS).find(|glyph| has(format!("tree-icon {name} {glyph}"), cx))
}

/// The "+" of `name`'s row, if it has one.
fn plus(name: &str, cx: &mut VisualTestContext) -> Option<&'static str> {
    PLUSES.into_iter().find(|id| has(format!("tree-plus {name} {id}"), cx))
}

#[gpui_kit::test]
fn each_row_shows_its_files_icon_and_its_folders_plus(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["bolt"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    for folder in ["card/red", "lore/places", "lore/creature types", "keywords", "art styles", "card art", "notes"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    for (file, text) in [
        ("card/red/fire.toml", "name = \"Fire\"\n"),
        ("lore/places/keep.md", "# Keep\n"),
        ("keywords/surge.toml", "name = \"Surge\"\n"),
        ("card art/bolt.png", ""),
        ("notes/plan.toml", "x = 1\n"),
        ("notes/plan.txt", "x\n"),
    ] {
        std::fs::write(root.join(file), text).unwrap();
    }
    workspace.update(cx, |this, cx| {
        for folder in ["card", "card/red", "lore", "lore/places", "keywords", "card art", "notes"] {
            this.expanded.insert(root.join(folder));
        }
        this.refresh_entries_from(cx);
        cx.notify();
    });
    draw(cx);
    let rows = [
        ("card", Some("▾"), Some("tree-new-card")),
        ("red", Some("▾"), None),
        ("fire.toml", Some("▤"), None),
        ("bolt.toml", Some("▤"), None),
        ("lore", Some("▾"), Some("tree-new-lore")),
        ("creature types", Some("▸"), Some("tree-new-creature-type")),
        ("places", Some("▾"), Some("tree-new-lore-in")),
        ("keep.md", Some("¶"), None),
        ("keywords", Some("▾"), Some("tree-new-keyword")),
        ("surge.toml", Some("✦"), None),
        ("art styles", Some("▸"), Some("tree-new-art-style")),
        ("card art", Some("▾"), None),
        ("bolt.png", Some("◩"), None),
        ("notes", Some("▾"), None),
        ("plan.toml", Some("⚙"), None),
        ("plan.txt", Some("·"), None),
        ("set.toml", Some("⚙"), None),
    ];
    let seen: Vec<_> = rows.iter().map(|(name, _, _)| (*name, icon(name, cx), plus(name, cx))).collect();
    assert_eq!(seen, rows);
    drop(dir);
}
