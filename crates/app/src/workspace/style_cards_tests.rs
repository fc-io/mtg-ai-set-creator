//! An art style's Preview: "Cards in this style (n)", kept live, and no
//! hint about reference images when the style lists none.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, VisualTestContext};

use super::Workspace;
use super::tests::workspace;

fn listed(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<(String, Option<String>)> {
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    workspace.read_with(cx, |this, cx| this.active_card_tab().expect("the style's tab").read(cx).cards_in_style())
}

fn row(name: &str, note: Option<&str>) -> (String, Option<String>) {
    (name.to_string(), note.map(str::to_string))
}

#[gpui_kit::test]
fn a_style_page_lists_the_cards_drawn_in_it(cx: &mut gpui_kit::TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    card::art_styles::copy_default(&root).unwrap();
    let write = |name: &str, text: &str| {
        let path = root.join(format!("card/{name}.toml"));
        std::fs::write(&path, format!("name = \"{name}\"\n{text}")).unwrap();
        path
    };
    write("Noir Knight", "mana_cost = \"{1}{B}\"\nart_style = \"noir\"\n");
    write("Anime Cat", "art_style = \"anime\"\n");
    write("Night Road", "layout = \"transform\"\n[[faces]]\nname = \"Dark Road\"\nart_style = \"noir\"\n");

    // Its own style, a face's, not another style's.
    let noir = root.join("art styles/noir.toml");
    workspace.update_in(cx, |this, window, cx| this.open_path(noir.clone(), window, cx));
    assert_eq!(listed(&workspace, cx), [row("Night Road // Dark Road", Some("Dark Road")), row("Noir Knight", None)]);

    // The set's default (none in set.toml: the built-in default), marked.
    let classic = root.join("art styles/classic-painterly.toml");
    workspace.update_in(cx, |this, window, cx| this.open_path(classic.clone(), window, cx));
    assert_eq!(
        listed(&workspace, cx),
        [row("alpha", Some("set default")), row("Night Road // Dark Road", Some("Night Road · set default"))]
    );

    // A card that changes style moves as cards change.
    let cat = write("Anime Cat", "");
    workspace.update_in(cx, |this, window, cx| this.files_changed([cat].into(), window, cx));
    assert_eq!(listed(&workspace, cx)[0], row("alpha", Some("set default")));
    assert_eq!(listed(&workspace, cx)[1], row("Anime Cat", Some("set default")));

    // Another set default empties it.
    let set = root.join("set.toml");
    std::fs::write(&set, "name = \"Test\"\ncode = \"TST\"\nart_style = \"noir\"\n").unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed([set].into(), window, cx));
    assert_eq!(listed(&workspace, cx), []);

    // No reference images: no hint about adding them; the empty list says so.
    let preview = include_str!("../art_styles_view/render.rs");
    assert!(!preview.contains("Add references") && preview.contains("No cards use this style yet."));
}
