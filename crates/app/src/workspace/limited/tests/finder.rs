//! Go to File in Limited: every added set's pages, events, builds and games.

use super::*;
use crate::palette::Palette;

fn open_finder(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<Palette> {
    cx.simulate_keystrokes("secondary-p");
    draw(cx);
    view.read_with(cx, |ws, _| ws.palette.as_ref().expect("the picker").view.clone())
}

fn find(palette: &Entity<Palette>, text: &str, cx: &mut VisualTestContext) -> Vec<String> {
    let input = palette.read_with(cx, |palette, _| palette.query().clone());
    input.update_in(cx, |input, window, cx| input.set_value("", window, cx));
    cx.simulate_input(text);
    draw(cx);
    palette.read_with(cx, |palette, _| palette.shown())
}

fn active(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> PathBuf {
    view.read_with(cx, |ws, cx| ws.active_item().expect("a tab").path(cx).to_path_buf())
}

#[gpui_kit::test]
fn it_finds_the_events_builds_games_and_pages_of_folded_sets(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP", "BET"]);
    let id = event(&stage.beta, true, 2);
    let begun = event(&stage.alpha, false, 0);
    let (view, cx) = open(Some(&stage.library), cx);
    view.update(cx, |ws, cx| {
        ws.toggle_expanded(stage.alpha.clone(), cx);
        ws.toggle_expanded(stage.beta.clone(), cx);
    });
    draw(cx);
    // A game of Beta's, named, its tab closed.
    view.update_in(cx, |ws, window, cx| ws.open_set_lobby(&stage.beta, None, window, cx).unwrap());
    draw(cx);
    let table = view.read_with(cx, |ws, _| ws.game_views().next().unwrap());
    let game = table.update(cx, |table, cx| {
        table.start(cx).unwrap();
        table.current().unwrap().id.clone()
    });
    view.update_in(cx, |ws, window, cx| {
        ws.rename_game(&stage.beta, &game, "Friday Finals", cx).unwrap();
        ws.close_tab(0, window, cx);
    });
    draw(cx);
    let name = |root: &Path, id: &str| crate::draft_view::EventSummary::read(root, id).unwrap().name;
    let palette = open_finder(&view, cx);
    // Everything, though every folder is folded: four pages a set, two
    // events, two builds and the game.
    assert_eq!(find(&palette, "", cx).len(), 4 * 2 + 2 + 2 + 1);
    let builds = find(&palette, "build 2", cx);
    assert_eq!(builds[0], format!("Build 2 · {}", name(&stage.beta, &id)));
    cx.simulate_keystrokes("enter");
    draw(cx);
    assert_eq!(active(&view, cx), Spot::Event(id.clone()).path(&stage.beta), "a build's is its event's tab");
    let palette = open_finder(&view, cx);
    assert_eq!(find(&palette, "", cx)[0], name(&stage.beta, &id), "the last opened comes first");
    assert!(find(&palette, "friday", cx)[0].contains("Friday Finals"));
    cx.simulate_keystrokes("enter");
    draw(cx);
    assert_eq!(active(&view, cx).file_name().unwrap().to_str().unwrap(), format!("{game}.resume"));
    // A page by its set.
    let palette = open_finder(&view, cx);
    assert_eq!(find(&palette, "alpha pick order", cx)[0], "Pick order");
    cx.simulate_keystrokes("enter");
    draw(cx);
    assert_eq!(active(&view, cx), Spot::PickOrder.path(&stage.alpha));
    let palette = open_finder(&view, cx);
    assert_eq!(find(&palette, "bet game lobby", cx)[0], "Game Lobby");
    // An event by its set, beside what is open.
    let found = find(&palette, "alp draft ·", cx);
    assert_eq!(found[0], name(&stage.alpha, &begun));
    cx.simulate_keystrokes("secondary-enter");
    draw(cx);
    assert_eq!(active(&view, cx), Spot::Event(begun).path(&stage.alpha));
    assert_eq!(view.read_with(cx, |ws, _| ws.panes.len()), 2);
    // Nothing of the set's own files, which are its editor's; the same key
    // closes it.
    let palette = open_finder(&view, cx);
    assert!(find(&palette, "set.toml", cx).is_empty());
    cx.simulate_keystrokes("secondary-p");
    assert!(view.read_with(cx, |ws, _| ws.palette.is_none()));
}

/// Events read, or come, while the picker is open join it: the row chosen
/// stays chosen.
#[gpui_kit::test]
fn what_is_read_later_joins_the_open_picker(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP"]);
    let (view, cx) = open(Some(&stage.library), cx);
    let palette = open_finder(&view, cx);
    assert_eq!(find(&palette, "", cx).len(), 4);
    cx.simulate_keystrokes("down down");
    let id = event(&stage.alpha, false, 0);
    let paths = [Spot::Event(id.clone()).path(&stage.alpha)].into();
    view.update_in(cx, |ws, window, cx| ws.limited_disk_changed(&stage.alpha, &paths, window, cx));
    draw(cx);
    assert_eq!(palette.read_with(cx, |palette, _| palette.shown()).len(), 5);
    cx.simulate_keystrokes("enter");
    draw(cx);
    assert_eq!(active(&view, cx), Spot::Lobby.path(&stage.alpha));
}
