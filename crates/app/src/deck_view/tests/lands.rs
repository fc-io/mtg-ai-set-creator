//! The land icons and Suggest Lands add the card of one of the format's
//! sets where one has it, by click, drag and menu, else the preset: the icons
//! one at random, all else always the same.
use super::quick_add::{field, write};
use super::select::{bounds, press};
use super::window::{click, deck_window, drag, draw, open};
use super::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Modifiers, MouseButton, VisualTestContext, WindowHandle};

const MOUNTAIN: usize = 3;
const FOREST: usize = 4;

/// A set beside the fixture's with these basic lands; `more` in its
/// `set.toml`.
fn add_set(fixture: &Fixture, code: &str, more: &str, lands: &[&str]) {
    let root = fixture.dir.path().join(code);
    fs::create_dir_all(root.join("card")).unwrap();
    fs::write(root.join("set.toml"), format!("name = '{code}'\ncode = '{code}'\n{more}")).unwrap();
    for (n, land) in lands.iter().enumerate() {
        let text = format!("name='{land}'\ntype_line='Basic Land — {land}'\ncollector_number='{}'", 90 + n);
        fs::write(root.join(format!("card/{}.toml", land.to_lowercase())), text).unwrap();
    }
    fixture.library.register(&[Candidate { path: root, name: code.into(), code: code.into() }]).unwrap();
}

/// A deck of 4 Bolts and 4 Bears of ALP, in a format of `sets`.
fn deck_in(
    cx: &mut TestAppContext,
    fixture: &Fixture,
    sets: &[&str],
    change: impl FnOnce(&mut DeckFile),
) -> (WindowHandle<DeckView>, VisualTestContext) {
    let sets: Vec<String> = sets.iter().map(|code| (*code).to_owned()).collect();
    fixture.library.new_collection(&sets, Some("Lands")).unwrap();
    let key = fixture.library.new_deck("Lands", "Gruul").unwrap();
    let mut deck = fixture.deck_file(&key);
    deck.main = vec!["4 ALP:bolt".into(), "4 ALP:bear".into()];
    change(&mut deck);
    fixture.library.save_deck(&key, &deck).unwrap();
    deck_window(cx, fixture, &key)
}

fn double_click(cx: &mut VisualTestContext, land: usize) {
    cx.update(|window, cx| window.double_click(("land-icon", land), cx));
    draw(cx);
}

/// Chooses `item` of an icon's right-click menu.
fn menu(cx: &mut VisualTestContext, land: usize, item: usize) {
    let at = bounds(cx, ("land-icon", land)).center();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    draw(cx);
    cx.update(|window, cx| window.within("popup-menu").click(item, cx));
    draw(cx);
}

#[gpui_kit::test]
fn the_icons_add_the_formats_own_land_and_the_preset_without_one(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    add_set(&fixture, "OWN", "", &["Mountain"]);
    let (window, mut cx) = deck_in(cx, &fixture, &["ALP", "OWN"], |_| {});
    let cx = &mut cx;
    double_click(cx, MOUNTAIN);
    let deck = open(window, cx);
    assert_eq!((deck.count_of(Part::Main, "OWN:mountain"), deck.basics.total()), (1, 0));
    // A drag, to another section.
    drag(cx, ("land-icon", MOUNTAIN), "side-new");
    let deck = open(window, cx);
    assert_eq!((deck.count_of(Part::Sideboard, "OWN:mountain"), deck.side_basics.total()), (1, 0));
    // No set has a Forest.
    double_click(cx, FOREST);
    drag(cx, ("land-icon", FOREST), "side-new");
    let deck = open(window, cx);
    assert_eq!((deck.basics.forest, deck.side_basics.forest), (1, 1));
    // The file has it as a card, and reads back so.
    cx.executor().advance_clock(SAVE_DELAY * 2);
    draw(cx);
    let saved = fixture.deck_file("Lands/Gruul");
    assert!(saved.main.contains(&"1 OWN:mountain".to_owned()), "{:?}", saved.main);
}

/// The printings of `land` in the main deck, with their copies.
fn printings(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, land: &str) -> Vec<String> {
    let mut lines = open(window, cx).main;
    lines.retain(|line| line.ends_with(&format!(":{land}")));
    lines
}

#[gpui_kit::test]
fn the_icons_take_a_printing_at_random_the_same_for_all_an_action_adds(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    add_set(&fixture, "OLD", "[scryfall]\nreleased = '1997-01-01'\n", &["Mountain", "Plains"]);
    add_set(&fixture, "NEW", "[scryfall]\nreleased = '2024-09-27'\n", &["Mountain", "Plains"]);
    add_set(&fixture, "OWN", "", &["Mountain"]);
    let (window, mut cx) = deck_in(cx, &fixture, &["ALP", "OLD", "NEW", "OWN"], |_| {});
    let cx = &mut cx;
    window
        .update(cx, |v, _, cx| {
            v.chance = card::print_run::sheets::Rng::new(7);
            v.roll_land(MOUNTAIN);
            cx.notify();
        })
        .unwrap();
    draw(cx);
    let clear = |cx: &mut VisualTestContext| {
        window
            .update(cx, |v, _, cx| {
                v.edit(cx, |deck, _| {
                    deck.main.truncate(2);
                    Ok(())
                })
                .unwrap()
            })
            .unwrap();
        draw(cx);
    };
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..12 {
        // Add 5: five of one, in one step to undo.
        menu(cx, MOUNTAIN, 1);
        let added = printings(window, cx, "mountain");
        assert!(added.len() == 1 && added[0].starts_with("5 "), "{added:?}");
        assert_eq!(open(window, cx).main_count(), 13, "nothing but Mountains");
        seen.insert(added[0].clone());
        window.update(cx, |v, _, cx| v.step_back(false, cx)).unwrap();
        assert_eq!(open(window, cx).main_count(), 8);
    }
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), ["5 NEW:mountain", "5 OLD:mountain", "5 OWN:mountain"]);
    // A drag adds what it shows, and the next may be another; so does a
    // double-click.
    let mut seen = std::collections::BTreeSet::new();
    for n in 0..24 {
        clear(cx);
        let shows = window.update(cx, |v, _, _| crate::deck_sections::Sections::land(v, MOUNTAIN)).unwrap();
        if n % 2 == 0 {
            drag(cx, ("land-icon", MOUNTAIN), "main-new")
        } else {
            double_click(cx, MOUNTAIN)
        }
        let Slot::Card(key) = shows else { panic!("a preset") };
        assert_eq!(printings(window, cx, "mountain"), [format!("1 {key}")]);
        seen.insert((n % 2, key));
    }
    let of = |way| seen.iter().filter(|(own, _)| *own == way).count();
    assert!(of(0) > 1 && of(1) > 1, "either way another comes: {seen:?}");
    let all: std::collections::BTreeSet<_> = seen.iter().map(|(_, key)| key).collect();
    assert_eq!(all.len(), 3, "{seen:?}");
}

#[gpui_kit::test]
fn lands_of_several_printings_share_piles(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    add_set(&fixture, "OLD", "", &["Mountain"]);
    add_set(&fixture, "NEW", "", &["Mountain"]);
    let (window, mut cx) = deck_in(cx, &fixture, &["ALP", "OLD", "NEW"], |_| {});
    let cx = &mut cx;
    window.update(cx, |v, _, cx| v.arrange(Part::Main, Some(Sort::Custom), None, cx).unwrap()).unwrap();
    draw(cx);
    let columns = open(window, cx).layout.main.columns.len();
    for land in ["OLD:mountain", "NEW:mountain", "OLD:mountain"] {
        window.update(cx, |v, _, _| v.rolled[MOUNTAIN] = Slot::Card(land.into())).unwrap();
        double_click(cx, MOUNTAIN);
    }
    let deck = open(window, cx);
    assert_eq!((deck.count_of(Part::Main, "OLD:mountain"), deck.count_of(Part::Main, "NEW:mountain")), (2, 1));
    assert_eq!(deck.layout.main.columns.len(), columns + 1, "one pile: {:?}", deck.layout.main.columns);
}

fn quick_add(cx: &mut VisualTestContext, text: &str) {
    click(cx, field("main"));
    press(cx, "secondary-a");
    write(cx, text);
    press(cx, "enter");
}

fn paste(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, list: &str) {
    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(list.into()));
    window.update(cx, |v, _, cx| v.paste(cx)).unwrap();
    draw(cx);
}

#[gpui_kit::test]
fn quick_add_and_a_pasted_list_give_the_newest_sets_land_every_time(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    add_set(&fixture, "OLD", "[scryfall]\nreleased = '1997-01-01'\n", &["Island", "Plains"]);
    add_set(&fixture, "NEW", "[scryfall]\nreleased = '2024-09-27'\n", &["Island", "Plains"]);
    let (window, mut cx) = deck_in(cx, &fixture, &["ALP", "OLD", "NEW"], |_| {});
    let cx = &mut cx;
    // The card shown is the one Enter adds.
    click(cx, field("main"));
    write(cx, "Island");
    let shown = window.update(cx, |v, window, cx| v.quick_shown(window, cx).0).unwrap();
    assert_eq!(shown, Some(Slot::Card("NEW:island".into())));
    quick_add(cx, "Island");
    assert_eq!(printings(window, cx, "island"), ["1 NEW:island"]);
    quick_add(cx, "3 Island");
    assert_eq!(printings(window, cx, "island"), ["4 NEW:island"]);
    paste(window, cx, "20 Island");
    assert_eq!(printings(window, cx, "island"), ["24 NEW:island"]);
    // A list that names a set keeps it.
    paste(window, cx, "2 Plains (OLD) 91");
    assert_eq!(printings(window, cx, "plains"), ["2 OLD:plains"]);
    assert_eq!(open(window, cx).basics.total(), 0);
}

#[gpui_kit::test]
fn quick_add_and_a_pasted_list_give_the_preset_when_no_set_has_the_land(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    add_set(&fixture, "OWN", "", &["Plains"]);
    let (window, mut cx) = deck_in(cx, &fixture, &["ALP", "OWN"], |_| {});
    let cx = &mut cx;
    quick_add(cx, "Island");
    assert_eq!(open(window, cx).basics.island, 1);
    paste(window, cx, "20 Island\n2 Plains");
    let deck = open(window, cx);
    assert_eq!((deck.basics.island, deck.basics.plains), (21, 0));
    assert_eq!(printings(window, cx, "plains"), ["2 OWN:plains"]);
}

#[gpui_kit::test]
fn the_icons_menu_adds_and_removes_every_printing(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    add_set(&fixture, "OWN", "", &["Mountain"]);
    let (window, mut cx) = deck_in(cx, &fixture, &["ALP", "OWN"], |deck| deck.basics.mountain = 2);
    let cx = &mut cx;
    let has = |cx: &mut VisualTestContext| {
        let deck = open(window, cx);
        (deck.basics.mountain, deck.count_of(Part::Main, "OWN:mountain"))
    };
    assert_eq!(has(cx), (2, 0), "a deck with presets is as it was");
    menu(cx, MOUNTAIN, 1);
    assert_eq!(has(cx), (2, 5));
    // The menu's count is of both.
    let counts = window.update(cx, |v, _, _| crate::deck_sections::Sections::added_basics(v).1).unwrap();
    assert_eq!(counts[MOUNTAIN], 7);
    // Remove One, then Remove All, past the separator.
    menu(cx, MOUNTAIN, 5);
    assert_eq!(has(cx), (1, 5));
    menu(cx, MOUNTAIN, 6);
    assert_eq!(has(cx), (0, 0));
}

#[gpui_kit::test]
fn suggest_lands_gives_the_formats_own_beside_presets(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    add_set(&fixture, "OWN", "", &["Mountain"]);
    let (window, mut cx) = deck_in(cx, &fixture, &["ALP", "OWN"], |deck| deck.basics.mountain = 3);
    let cx = &mut cx;
    click(cx, "suggest-lands");
    let deck = open(window, cx);
    assert_eq!((deck.main_count(), deck.basics.mountain), (60, 0));
    assert_eq!(deck.count_of(Part::Main, "OWN:mountain") + deck.basics.forest, 52);
    assert!(deck.basics.forest > 0 && deck.count_of(Part::Main, "OWN:mountain") > 0);
    click(cx, "suggest-lands");
    assert_eq!(open(window, cx).main, deck.main);
}
