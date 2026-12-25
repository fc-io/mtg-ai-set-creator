// Not `super::*`: its `gpui_kit::*` would make `#[test]` gpui's own.
use super::area::Drag;
use super::list::DeckAction;
use super::menu::{CardAction, Target};
use super::{DeckEvent, DeckView, Naming, Page, SAVE_DELAY, Shown};
use card::decks::{self, DeckFile, Part, Slot, Sort};
use card::play::{Candidate, Library};
use gpui_kit::{AppContext as _, Entity, TestAppContext};
use std::cell::RefCell;
use std::fs;
use std::rc::Rc;
use std::time::Duration;

const BOLT: &str = "name='Bolt'\nmana_cost='{R}'\ntype_line='Instant'\nrarity='common'\nrules_text='Deal 3 damage.'";

/// Two small sets and a Play library knowing both, the first (ALP) used
/// for constructed and the second (BET) not.
struct Fixture {
    dir: tempfile::TempDir,
    library: Library,
}

impl Fixture {
    fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let set = |name: &str, code: &str, cards: &[(&str, &str)]| {
            let root = dir.path().join(name);
            fs::create_dir_all(root.join("card")).unwrap();
            fs::write(root.join("set.toml"), format!("name = '{name}'\ncode = '{code}'\n")).unwrap();
            for (id, text) in cards {
                fs::write(root.join(format!("card/{id}.toml")), text).unwrap();
            }
            Candidate { path: root, name: name.into(), code: code.into(), constructed: code == "ALP" }
        };
        let alpha = set(
            "Alpha",
            "ALP",
            &[
                ("bolt", BOLT),
                ("bear", "name='Bear'\nmana_cost='{1}{G}'\ntype_line='Creature — Bear'\nrarity='common'"),
                ("giant", "name='Giant'\nmana_cost='{5}{R}{R}'\ntype_line='Creature — Giant'\nrarity='rare'"),
                ("peak", "name='Snowy Peak'\ntype_line='Land'\nrules_text='{T}: Add {R}.'"),
                ("goblin", "name='Goblin'\ntype_line='Token Creature — Goblin'"),
            ],
        );
        let beta = set("Beta", "BET", &[("owl", "name='Owl'\nmana_cost='{1}{U}'\ntype_line='Creature — Bird'")]);
        let library = Library::open(&dir.path().join("play")).unwrap();
        library.register(&[alpha, beta]).unwrap();
        Fixture { dir, library }
    }

    fn deck_file(&self, stem: &str) -> DeckFile {
        self.library.deck(stem).unwrap()
    }

    fn messages(&self) -> Vec<String> {
        let log = self.library.history().unwrap().log(0, 50).unwrap();
        log.into_iter().map(|commit| commit.entry.message).collect()
    }
}

fn view(cx: &mut TestAppContext, fixture: &Fixture) -> Entity<DeckView> {
    let library = fixture.library.clone();
    let view = cx.new(|cx| DeckView::new(library, cx));
    view.update(cx, |v, cx| v.ensure_pool(cx));
    cx.run_until_parked();
    view
}

/// A view with a new deck called `name` open in the builder.
fn building(cx: &mut TestAppContext, fixture: &Fixture, name: &str) -> (Entity<DeckView>, String) {
    let view = view(cx, fixture);
    let stem = view.update(cx, |v, cx| {
        v.new_deck(name, cx).unwrap();
        assert_eq!(v.page, Page::Builder);
        v.open.as_ref().unwrap().stem.clone()
    });
    (view, stem)
}

fn events(cx: &mut TestAppContext, view: &Entity<DeckView>) -> Rc<RefCell<Vec<String>>> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = seen.clone();
    cx.update(|cx| {
        cx.subscribe(view, move |_, event: &DeckEvent, _| {
            log.borrow_mut().push(match event {
                DeckEvent::Changed => "changed".to_owned(),
                DeckEvent::EditCard(path) => format!("edit {}", path.file_name().unwrap().to_string_lossy()),
                DeckEvent::Play(stem) => format!("play {stem}"),
            })
        })
        .detach()
    });
    seen
}

fn deck(view: &Entity<DeckView>, cx: &mut TestAppContext) -> DeckFile {
    view.read_with(cx, |v, _| v.open.as_ref().unwrap().deck.clone())
}

/// Lets the 500 ms save and the commit after it run.
fn settle(cx: &mut TestAppContext) {
    cx.executor().advance_clock(SAVE_DELAY + Duration::from_millis(10));
    cx.run_until_parked();
    cx.executor().advance_clock(card::history::IDLE_DELAY + Duration::from_millis(10));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn decks_are_made_renamed_duplicated_deleted_and_restored_each_committed(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, stem) = building(cx, &fixture, "Burn");
    view.update(cx, |v, cx| {
        v.show_decks(cx);
        assert_eq!(v.decks.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Burn"]);
        v.start_naming(Naming::Rename(stem.clone()));
        v.finish_naming("Fire", cx).unwrap();
        assert_eq!(v.decks[0].name, "Fire");
        v.deck_action(&stem, DeckAction::Duplicate, cx).unwrap();
        assert_eq!(v.decks.len(), 2);
        let copy = match v.naming.clone() {
            Some(Naming::Rename(copy)) => copy,
            other => panic!("the copy waits for its name: {other:?}"),
        };
        v.finish_naming("Fire Again", cx).unwrap();
        v.deck_action(&copy, DeckAction::Delete, cx).unwrap();
        assert_eq!(v.decks.len(), 1);
        assert_eq!(v.deleted.len(), 1);
        let id = v.deleted[0].id.clone();
        v.restore(&id, cx).unwrap();
        assert_eq!(v.decks.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Fire", "Fire Again"]);
        assert!(v.deleted.is_empty());
    });
    let messages = fixture.messages();
    for message in [
        "Create deck Burn",
        "Rename deck Burn to Fire",
        "Duplicate deck Fire as Fire copy",
        "Rename deck Fire copy to Fire Again",
        "Delete deck Fire Again",
        "Restore deck Fire Again",
    ] {
        assert!(messages.iter().any(|m| m == message), "{message} is missing from {messages:?}");
    }
}

#[gpui_kit::test]
fn cards_are_added_by_double_click_drag_and_menu_and_held_as_stacks(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, stem) = building(cx, &fixture, "Burn");
    view.update(cx, |v, cx| {
        assert!(v.shown.contains(&"ALP:bolt".to_owned()));
        assert!(!v.shown.iter().any(|key| key == "ALP:goblin"), "tokens are left out of the pool");
        assert!(!v.shown.iter().any(|key| key.starts_with("BET:")), "only the sets used for constructed");
        // A double-click adds one to the main deck.
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        // A drag from the pool to the main deck's first column.
        let drag = Drag { stem: stem.clone(), from: None, slot: Slot::Card("ALP:bear".into()) };
        v.drop_on(&drag, Part::Main, Some((0, 0)), cx).unwrap();
        // The menu's Add to Sideboard.
        v.act(&Target::Pool("ALP:giant".into()), CardAction::AddSide, cx).unwrap();
        let open = &v.open.as_ref().unwrap().deck;
        assert_eq!(open.count_of(Part::Main, "ALP:bolt"), 2);
        assert_eq!(open.count_of(Part::Main, "ALP:bear"), 1);
        assert_eq!(open.count_of(Part::Sideboard, "ALP:giant"), 1);
        // Bolt's two copies are one stack, counted as two.
        let layout = open.shown_layout(&v.pool.cards);
        let stacks: Vec<&Slot> = layout.main.columns.iter().flatten().collect();
        assert_eq!(stacks.iter().filter(|s| ***s == Slot::Card("ALP:bolt".into())).count(), 1);
        assert_eq!(open.stack_count(Part::Main, &Slot::Card("ALP:bolt".into())), 2);
        assert_eq!(layout.main.sort, Sort::Custom, "the drag landed where it was dropped");
        assert_eq!(layout.main.columns[0][0], Slot::Card("ALP:bear".into()));
        // The stack's menu.
        let labels = |v: &DeckView, target: &Target| {
            v.menu_items(target).into_iter().flatten().map(|(label, _)| label).collect::<Vec<_>>()
        };
        let bolt = Target::Stack(Part::Main, Slot::Card("ALP:bolt".into()));
        assert_eq!(
            labels(v, &bolt),
            ["Add One", "Remove One", "Remove All", "Move One to Sideboard", "Move All to Sideboard", "Edit Card"]
        );
        assert_eq!(labels(v, &Target::Pool("ALP:bolt".into())), ["Add to Main Deck", "Add to Sideboard", "Edit Card"]);
        assert_eq!(labels(v, &Target::Stack(Part::Main, Slot::Basic(3))), ["Add One", "Remove One", "Remove All"]);
        v.act(&bolt, CardAction::AddOne, cx).unwrap();
        v.act(&bolt, CardAction::RemoveOne, cx).unwrap();
        assert_eq!(deck_count(v, Part::Main, "ALP:bolt"), 2);
        // Dragged back to the pool: one copy out.
        let back = Drag { stem: stem.clone(), from: Some(Part::Main), slot: Slot::Card("ALP:bolt".into()) };
        v.edit(cx, |deck, _| {
            deck.add_slot(back.from.unwrap(), &back.slot, -1);
            Ok(())
        })
        .unwrap();
        assert_eq!(deck_count(v, Part::Main, "ALP:bolt"), 1);
        v.act(&bolt, CardAction::RemoveAll, cx).unwrap();
        assert_eq!(deck_count(v, Part::Main, "ALP:bolt"), 0);
    });
}

fn deck_count(v: &DeckView, part: Part, key: &str) -> u32 {
    let open = v.open.as_ref().unwrap();
    assert_eq!(open.counts, decks::Counts::of(&open.deck), "the counts follow every edit");
    open.counts.get(part, key)
}

/// The counts the view draws with are the deck's as it is now.
fn counts_follow_the_deck(view: &Entity<DeckView>, cx: &mut TestAppContext) {
    view.read_with(cx, |v, _| {
        let open = v.open.as_ref().unwrap();
        assert_eq!(open.counts, decks::Counts::of(&open.deck));
    });
}

#[gpui_kit::test]
fn cards_move_between_the_main_deck_and_the_sideboard(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, stem) = building(cx, &fixture, "Burn");
    view.update(cx, |v, cx| {
        for _ in 0..4 {
            v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        }
        let bolt = Slot::Card("ALP:bolt".into());
        let main = Target::Stack(Part::Main, bolt.clone());
        v.act(&main, CardAction::MoveOne, cx).unwrap();
        assert_eq!((deck_count(v, Part::Main, "ALP:bolt"), deck_count(v, Part::Sideboard, "ALP:bolt")), (3, 1));
        // A drag to the sideboard's new column moves one more.
        let drag = Drag { stem: stem.clone(), from: Some(Part::Main), slot: bolt.clone() };
        v.drop_on(&drag, Part::Sideboard, Some((1, 0)), cx).unwrap();
        assert_eq!((deck_count(v, Part::Main, "ALP:bolt"), deck_count(v, Part::Sideboard, "ALP:bolt")), (2, 2));
        v.act(&Target::Stack(Part::Sideboard, bolt.clone()), CardAction::MoveAll, cx).unwrap();
        assert_eq!((deck_count(v, Part::Main, "ALP:bolt"), deck_count(v, Part::Sideboard, "ALP:bolt")), (4, 0));
        // An added basic stays in the main deck.
        v.act(&Target::Stack(Part::Main, Slot::Basic(3)), CardAction::AddOne, cx).unwrap();
        let basic = Drag { stem: stem.clone(), from: Some(Part::Main), slot: Slot::Basic(3) };
        assert!(v.drop_on(&basic, Part::Sideboard, None, cx).is_err());
        assert_eq!(v.open.as_ref().unwrap().deck.basics.mountain, 1);
    });
}

#[gpui_kit::test]
fn a_sort_then_a_drag_is_custom_and_survives_saving_and_reopening(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, stem) = building(cx, &fixture, "Burn");
    view.update(cx, |v, cx| {
        for key in ["ALP:bolt", "ALP:bear", "ALP:giant", "ALP:peak"] {
            v.add_card(key, Part::Main, cx).unwrap();
        }
        v.sort_area(Part::Main, Sort::Color, cx).unwrap();
        let layout = v.open.as_ref().unwrap().deck.shown_layout(&v.pool.cards);
        assert_eq!(layout.main.sort, Sort::Color);
        // Red (bolt, giant), green (bear), lands (peak).
        assert_eq!(layout.main.columns.len(), 3);
        // Giant to an empty column at the end.
        let drag = Drag { stem: stem.clone(), from: Some(Part::Main), slot: Slot::Card("ALP:giant".into()) };
        v.drop_on(&drag, Part::Main, Some((3, 0)), cx).unwrap();
        assert_eq!(v.open.as_ref().unwrap().deck.layout.main.sort, Sort::Custom);
    });
    let before = deck(&view, cx);
    settle(cx);
    assert_eq!(fixture.deck_file(&stem), before, "the file is what the builder shows");
    assert_eq!(before.main.last().map(String::as_str), Some("1 ALP:giant"), "the list follows the columns");
    // Another view opening the deck sees the same arrangement.
    let again = view_of(cx, &fixture, &stem);
    let (shown, layout) = again.read_with(cx, |v, _| {
        let open = &v.open.as_ref().unwrap().deck;
        (open.shown_layout(&v.pool.cards), open.layout.clone())
    });
    assert_eq!(layout.main.sort, Sort::Custom);
    assert_eq!(shown.main.columns.last().unwrap(), &[Slot::Card("ALP:giant".into())]);
}

fn view_of(cx: &mut TestAppContext, fixture: &Fixture, stem: &str) -> Entity<DeckView> {
    let view = view(cx, fixture);
    view.update(cx, |v, cx| v.open_deck(stem, cx).unwrap());
    view
}

#[gpui_kit::test]
fn basics_and_suggest_lands_fill_the_deck_to_sixty(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, _) = building(cx, &fixture, "Burn");
    view.update(cx, |v, cx| {
        for _ in 0..4 {
            v.add_card("ALP:bolt", Part::Main, cx).unwrap();
            v.add_card("ALP:bear", Part::Main, cx).unwrap();
        }
        let plains = Target::Stack(Part::Main, Slot::Basic(0));
        v.act(&plains, CardAction::AddOne, cx).unwrap();
        assert_eq!(v.open.as_ref().unwrap().deck.basics.plains, 1);
        v.suggest_lands(cx).unwrap();
        let deck = &v.open.as_ref().unwrap().deck;
        assert_eq!(deck.main_count(), 60);
        let [w, u, b, r, g] = deck.basics.counts();
        assert_eq!((w, u, b), (0, 0, 0));
        assert!(r > 0 && g > 0, "{r} {g}");
        // Added basics show as stacks in the main deck.
        let layout = deck.shown_layout(&v.pool.cards);
        assert!(layout.main.find(&Slot::Basic(3)).is_some() && layout.main.find(&Slot::Basic(4)).is_some());
    });
}

#[gpui_kit::test]
fn hints_show_and_never_block(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, stem) = building(cx, &fixture, "Burn");
    let seen = events(cx, &view);
    view.update(cx, |v, cx| {
        for _ in 0..5 {
            v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        }
        let facts = v.facts().unwrap();
        let has = |part: &str| facts.hints.iter().any(|hint| hint.contains(part));
        assert!(has("5 copies of Bolt") && has("The main deck has 5 cards"), "{:?}", facts.hints);
        assert_eq!((facts.main, facts.curve[1], facts.colors[3]), (5, 5, 5));
        v.play(cx).unwrap();
    });
    assert_eq!(fixture.deck_file(&stem).count_of(Part::Main, "ALP:bolt"), 5, "saved, hints and all");
    assert!(seen.borrow().contains(&format!("play {stem}")), "{:?}", seen.borrow());
}

#[gpui_kit::test]
fn a_card_of_a_set_not_used_for_constructed_shows_its_hint(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let mut file = DeckFile::named("Birds");
    file.main = vec!["4 BET:owl".into(), "2 ALP:bear".into()];
    fixture.library.save_deck("birds", &file).unwrap();
    let view = view_of(cx, &fixture, "birds");
    view.update(cx, |v, cx| {
        let hints = v.facts().unwrap().hints;
        assert!(hints.iter().any(|hint| hint.contains("isn't used for constructed")), "{hints:?}");
        // The owl is still in the deck, in a column of its own.
        let layout = v.open.as_ref().unwrap().deck.shown_layout(&v.pool.cards);
        let last = layout.main.columns.last().unwrap();
        assert_eq!(decks::heading(Sort::Cost, &last[0], &v.pool.cards).as_deref(), Some("Not in the pool"));
        // Edits still save.
        v.add_card("ALP:bear", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    assert_eq!(fixture.deck_file("birds").count_of(Part::Main, "BET:owl"), 4);
}

#[gpui_kit::test]
fn edits_are_saved_after_the_debounce_and_committed(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, stem) = building(cx, &fixture, "Burn");
    let seen = events(cx, &view);
    view.update(cx, |v, cx| v.add_card("ALP:bolt", Part::Main, cx).unwrap());
    assert_eq!(fixture.deck_file(&stem).main_count(), 0, "not written before the debounce");
    cx.executor().advance_clock(SAVE_DELAY + Duration::from_millis(10));
    cx.run_until_parked();
    assert_eq!(fixture.deck_file(&stem), deck(&view, cx));
    assert!(!fixture.library.pending().unwrap().is_empty(), "the commit waits for the edits to settle");
    cx.executor().advance_clock(card::history::IDLE_DELAY + Duration::from_millis(10));
    cx.run_until_parked();
    assert!(fixture.library.pending().unwrap().is_empty());
    assert_eq!(fixture.messages()[0], "Save deck Burn");
    assert!(seen.borrow().contains(&"changed".to_owned()));
    // Leaving the builder saves at once.
    view.update(cx, |v, cx| {
        v.edit(cx, |deck, _| {
            deck.notes = "Burn them out.".into();
            Ok(())
        })
        .unwrap();
        v.show_decks(cx);
    });
    assert_eq!(fixture.deck_file(&stem).notes, "Burn them out.");
}

#[gpui_kit::test]
fn a_deck_changed_on_disk_is_read_again_unless_edits_wait(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, stem) = building(cx, &fixture, "Burn");
    let mut outside = fixture.deck_file(&stem);
    outside.main = vec!["3 ALP:bear".into()];
    // A file system's time may not move between two quick writes.
    std::thread::sleep(Duration::from_millis(20));
    fixture.library.save_deck(&stem, &outside).unwrap();
    view.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    assert_eq!(deck(&view, cx).count_of(Part::Main, "ALP:bear"), 3, "read again");
    counts_follow_the_deck(&view, cx);
    // With an edit waiting, the edit is kept and saved over the file.
    view.update(cx, |v, cx| v.add_card("ALP:bolt", Part::Main, cx).unwrap());
    outside.main = vec!["1 ALP:giant".into()];
    std::thread::sleep(Duration::from_millis(20));
    fixture.library.save_deck(&stem, &outside).unwrap();
    view.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    let kept = deck(&view, cx);
    assert_eq!((kept.count_of(Part::Main, "ALP:bolt"), kept.count_of(Part::Main, "ALP:giant")), (1, 0));
    counts_follow_the_deck(&view, cx);
    assert!(view.read_with(cx, |v, _| v.notice.clone()).unwrap().contains("your edits are kept"));
    settle(cx);
    assert_eq!(fixture.deck_file(&stem), kept);
}

#[gpui_kit::test]
fn edit_card_and_play_this_deck_send_their_events(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, stem) = building(cx, &fixture, "Burn");
    let seen = events(cx, &view);
    view.update(cx, |v, cx| {
        v.act(&Target::Pool("ALP:bolt".into()), CardAction::Edit, cx).unwrap();
        v.add_card("ALP:bear", Part::Main, cx).unwrap();
        v.act(&Target::Stack(Part::Main, Slot::Card("ALP:bear".into())), CardAction::Edit, cx).unwrap();
        assert_eq!(
            v.card_file("ALP:bolt").unwrap(),
            fixture.dir.path().join("Alpha/card/bolt.toml").canonicalize().unwrap()
        );
        v.deck_action(&stem, DeckAction::Play, cx).unwrap();
    });
    let seen = seen.borrow();
    assert_eq!(seen[0], "edit bolt.toml");
    assert_eq!(seen[1], "edit bear.toml");
    assert!(seen.contains(&format!("play {stem}")));
}

#[gpui_kit::test]
fn the_pool_filters_sorts_and_follows_the_sets_used(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, _) = building(cx, &fixture, "Birds");
    view.update(cx, |v, _| {
        v.filter.text = "damage".into();
        v.refilter();
        assert_eq!(v.shown, ["ALP:bolt"]);
        v.filter.text.clear();
        v.filter.cards.toggle_type("creature");
        v.refilter();
        assert_eq!(v.shown, ["ALP:bear", "ALP:giant"]);
        v.filter.cards.rarities = vec!["rare".into()];
        v.refilter();
        assert_eq!(v.shown, ["ALP:giant"]);
        v.filter = Default::default();
        v.filter.sort = super::pool::PoolSort::ManaValue;
        v.refilter();
        assert_eq!(v.shown, ["ALP:bolt", "ALP:bear", "ALP:giant", "ALP:peak"]);
        v.hover = Some(Shown::Pool("ALP:bolt".into()));
    });
    // Beta used for constructed too: the pool reads it again.
    let (mut sets, _) = fixture.library.sets();
    sets.set_constructed("BET", true);
    fixture.library.save_sets(&sets).unwrap();
    view.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert!(v.shown.contains(&"BET:owl".to_owned()), "{:?}", v.shown);
        v.filter.sets = vec!["BET".into()];
        v.refilter();
        assert_eq!(v.shown, ["BET:owl"]);
    });
}

#[gpui_kit::test]
fn draw_seven_draws_from_the_main_deck_only(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, _) = building(cx, &fixture, "Burn");
    view.update(cx, |v, cx| {
        for _ in 0..4 {
            v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        }
        v.add_card("ALP:giant", Part::Sideboard, cx).unwrap();
        v.act(&Target::Stack(Part::Main, Slot::Basic(3)), CardAction::AddOne, cx).unwrap();
        v.draw_seven();
        assert_eq!(v.hand.len(), 5, "all five main-deck cards");
        assert!(!v.hand.contains(&Slot::Card("ALP:giant".into())));
        // An edit to the main deck puts the hand away.
        v.add_card("ALP:bear", Part::Main, cx).unwrap();
        assert!(v.hand.is_empty());
    });
}
