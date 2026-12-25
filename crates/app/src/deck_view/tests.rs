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
                DeckEvent::Play(stem, _) => format!("play {stem}"),
                DeckEvent::Show => "show".to_owned(),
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
    // With an edit waiting, the edits are kept...
    view.update(cx, |v, cx| v.add_card("ALP:bolt", Part::Main, cx).unwrap());
    outside.main = vec!["1 ALP:giant".into()];
    std::thread::sleep(Duration::from_millis(20));
    fixture.library.save_deck(&stem, &outside).unwrap();
    view.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    let kept = deck(&view, cx);
    assert_eq!((kept.count_of(Part::Main, "ALP:bolt"), kept.count_of(Part::Main, "ALP:giant")), (1, 0));
    counts_follow_the_deck(&view, cx);
    // ...as a deck of their own: the file keeps what was saved elsewhere.
    let copy = view.read_with(cx, |v, _| v.open.as_ref().unwrap().stem.clone());
    assert_ne!(copy, stem);
    assert!(view.read_with(cx, |v, _| v.notice.clone()).unwrap().contains("while you edited it"));
    settle(cx);
    assert_eq!(fixture.deck_file(&stem), outside);
    assert_eq!(fixture.deck_file(&copy), kept);
}

/// A second app on the same Play library, with its own `Library`, with the
/// deck `stem` open in its builder. Its window is never drawn, so it never
/// polls: a window left behind another, or one whose poll hasn't come
/// round yet.
fn other_app(cx: &mut TestAppContext, fixture: &Fixture, stem: &str) -> Entity<DeckView> {
    let library = Library::open(fixture.library.root()).unwrap();
    let view = cx.new(|cx| DeckView::new(library, cx));
    view.update(cx, |v, cx| v.open_deck(stem, cx).unwrap());
    cx.run_until_parked();
    view
}

/// The open deck's stem and the notice of `view`.
fn open_and_notice(view: &Entity<DeckView>, cx: &mut TestAppContext) -> (String, String) {
    view.read_with(cx, |v, _| (v.open.as_ref().unwrap().stem.clone(), v.notice.clone().unwrap_or_default()))
}

#[gpui_kit::test]
fn a_save_never_writes_over_another_apps_save_of_the_same_deck(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let b = other_app(cx, &fixture, &stem);
    // A saves an edit; B, which hasn't looked since, then saves one of its own.
    a.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    b.update(cx, |v, cx| {
        v.add_card("ALP:bear", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    let held = |deck: &DeckFile| (deck.count_of(Part::Main, "ALP:bolt"), deck.count_of(Part::Main, "ALP:bear"));
    let saved_by_a = fixture.deck_file(&stem);
    assert_eq!(held(&saved_by_a), (1, 0), "A's save stands");
    // B's edits are a deck of their own, open in B, which says so.
    let (copy, notice) = open_and_notice(&b, cx);
    assert_ne!(copy, stem);
    let kept = fixture.deck_file(&copy);
    assert_eq!(held(&kept), (0, 1), "B's edits");
    assert_eq!(kept.name, "Burn (your version)");
    assert_eq!(deck(&b, cx), kept);
    assert!(notice.contains("Another window or app saved Burn while you edited it"), "{notice}");
    // From then on B saves its own deck, and A's is left as A saved it.
    b.update(cx, |v, cx| {
        v.add_card("ALP:giant", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    assert_eq!(fixture.deck_file(&copy).count_of(Part::Main, "ALP:giant"), 1);
    assert_eq!(fixture.deck_file(&stem), saved_by_a);
    settle(cx);
    assert!(fixture.messages().iter().any(|m| m == "Create deck Burn (your version)"), "{:?}", fixture.messages());
}

#[gpui_kit::test]
fn a_save_after_another_app_deleted_the_deck_or_broke_its_file_keeps_both(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let b = other_app(cx, &fixture, &stem);
    // Deleted in A: B's save writes it again, and says so.
    a.update(cx, |v, cx| v.deck_action(&stem, DeckAction::Delete, cx).unwrap());
    b.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    assert_eq!(fixture.deck_file(&stem).count_of(Part::Main, "ALP:bolt"), 1);
    let (open, notice) = open_and_notice(&b, cx);
    assert_eq!(open, stem);
    assert!(notice.contains("Burn was deleted elsewhere while you edited it"), "{notice}");
    assert_eq!(fixture.library.deleted_decks().len(), 1, "the deleted one can still be restored");
    // A file that no longer reads is left as it is: B's edits go to a
    // deck of their own.
    let file = decks::path(fixture.library.root(), &stem);
    fs::write(&file, "main = [").unwrap();
    b.update(cx, |v, cx| {
        v.add_card("ALP:bear", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    assert_eq!(fs::read_to_string(&file).unwrap(), "main = [");
    let (copy, notice) = open_and_notice(&b, cx);
    assert_ne!(copy, stem);
    let kept = fixture.deck_file(&copy);
    assert_eq!((kept.count_of(Part::Main, "ALP:bolt"), kept.count_of(Part::Main, "ALP:bear")), (1, 1));
    assert!(notice.contains("Burn's file no longer reads, so it is left as it is"), "{notice}");
}

/// A saves an edit to the deck B has open; then B, which hasn't looked
/// since, saves an edit of its own. B's open deck and notice after.
fn conflict(cx: &mut TestAppContext, a: &Entity<DeckView>, b: &Entity<DeckView>) -> (String, String) {
    let stem = b.read_with(cx, |v, _| v.open.as_ref().unwrap().stem.clone());
    a.update(cx, |v, cx| {
        v.open_deck(&stem, cx).unwrap();
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    b.update(cx, |v, cx| {
        v.add_card("ALP:bear", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    open_and_notice(b, cx)
}

#[gpui_kit::test]
fn a_copy_of_a_copy_is_numbered_not_named_twice(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let b = other_app(cx, &fixture, &stem);
    let c = other_app(cx, &fixture, &stem);
    let name = |stem: &str| fixture.deck_file(stem).name;
    let (first, _) = conflict(cx, &a, &b);
    assert_eq!(name(&first), "Burn (your version)");
    // Another conflict, on the copy B now has open.
    let (second, notice) = conflict(cx, &a, &b);
    assert_eq!(name(&second), "Burn (your version 2)");
    assert!(notice.contains("Another window or app saved Burn (your version) while you edited it"), "{notice}");
    assert!(notice.contains("your edits are now the deck \"Burn (your version 2)\""), "{notice}");
    // And one on Burn itself, in a third window: the next free number.
    let (third, _) = conflict(cx, &a, &c);
    assert_eq!(name(&third), "Burn (your version 3)");
    assert_eq!(decks::stems(fixture.library.root()).len(), 4);
}

#[gpui_kit::test]
fn a_copy_that_cant_be_written_leaves_nothing_and_keeps_the_edits_here(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let b = other_app(cx, &fixture, &stem);
    let root = fixture.library.root().to_path_buf();
    // The copy's file can't be written (`project::refuse_writes`).
    let copy = decks::new_stem(&root, "Burn (your version)");
    let blocker = card::project::refuse_writes(&decks::path(&root, &copy));
    let before = decks::stems(&root);
    let (open, _) = conflict(cx, &a, &b);
    assert_eq!(decks::stems(&root), before, "no deck was made, empty or not");
    assert_eq!(fixture.deck_file(&stem).count_of(Part::Main, "ALP:bear"), 0, "A's save stands");
    let (error, edit) = b.read_with(cx, |v, _| {
        (v.error.clone().unwrap_or_default(), v.open.as_ref().unwrap().deck.count_of(Part::Main, "ALP:bear"))
    });
    assert!(error.contains("Your edits couldn't be saved"), "{error}");
    assert!(error.contains("They are still in this window"), "{error}");
    assert_eq!((open, edit), (stem.clone(), 1), "B still has the deck open, with its edit");
    // Going back to the decks doesn't drop them: the builder stays.
    b.update(cx, |v, cx| v.show_decks(cx));
    b.read_with(cx, |v, _| assert!(v.page == Page::Builder && v.open.is_some()));
    // Once the file can be written, the next try makes the copy, whole.
    drop(blocker);
    b.update(cx, |v, cx| v.show_decks(cx));
    let (page, error, notice) = b.read_with(cx, |v, _| (v.page, v.error.clone(), v.notice.clone().unwrap_or_default()));
    assert_eq!((page, error), (Page::Decks, None));
    assert!(notice.contains("your edits are now the deck \"Burn (your version)\""), "on the Decks page: {notice}");
    let kept = fixture.deck_file(&copy);
    assert_eq!((kept.name.as_str(), kept.count_of(Part::Main, "ALP:bear")), ("Burn (your version)", 1));
    let mut files: Vec<String> =
        fs::read_dir(root.join(decks::DIR)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    let mut expected = [format!("{stem}.toml"), format!("{copy}.toml")];
    files.sort();
    expected.sort();
    assert_eq!(files, expected, "nothing left of the try that failed");
}

#[gpui_kit::test]
fn a_copy_with_a_long_name_is_made_once_and_saved_after(cx: &mut TestAppContext) {
    // At the 200-byte limit with its " (your version)", one byte over, far
    // over, and two-byte letters where the cut falls.
    for name in ["B".repeat(185), "B".repeat(186), "B".repeat(250), "ö".repeat(100)] {
        let fixture = Fixture::new();
        let (a, stem) = building(cx, &fixture, "Burn");
        a.update(cx, |v, cx| {
            v.edit(cx, |deck, _| {
                deck.name = name.clone();
                Ok(())
            })
            .unwrap();
            v.save_now(cx);
        });
        let b = other_app(cx, &fixture, &stem);
        let (copy, _) = conflict(cx, &a, &b);
        let kept = fixture.deck_file(&copy);
        let len = name.len();
        assert!(kept.name.len() <= 200 && kept.name.ends_with(" (your version)"), "{len}: {}", kept.name);
        assert!(name.starts_with(kept.name.trim_end_matches(" (your version)")), "{len}: {}", kept.name);
        assert_eq!(deck(&b, cx).name, kept.name, "{len}: the builder names it as the file does");
        // Later edits are saved to the copy, no further copies made.
        for card in ["ALP:giant", "ALP:bolt"] {
            b.update(cx, |v, cx| {
                v.add_card(card, Part::Main, cx).unwrap();
                v.save_now(cx);
            });
        }
        assert_eq!(decks::stems(fixture.library.root()).len(), 2, "{len}: one copy");
        assert_eq!(fixture.deck_file(&copy), deck(&b, cx), "{len}");
        // A conflict on the copy numbers the next, its number kept whole.
        let (second, _) = conflict(cx, &a, &b);
        let next = fixture.deck_file(&second).name;
        assert!(next.len() <= 200 && next.ends_with(" (your version 2)"), "{len}: {next}");
    }
}

#[gpui_kit::test]
fn what_a_save_wrote_is_what_the_next_save_checks_against(cx: &mut TestAppContext) {
    // A deck a newer version arranged, with an entry this one doesn't
    // know in its second column: it is written back where it can be.
    let fixture = Fixture::new();
    let text = "name = 'Newer'\nmain = ['1 ALP:bolt', '1 ALP:bear']\n\n[layout.main]\nsort = 'custom'\n\
                columns = [['ALP:bolt'], [{ future = 'x' }, 'ALP:bear']]\n";
    fs::write(decks::path(fixture.library.root(), "newer"), text).unwrap();
    let view = view(cx, &fixture);
    view.update(cx, |v, cx| v.open_deck("newer", cx).unwrap());
    // The Bear goes, and its column with it; then two more edits.
    for (card, delta) in [("ALP:bear", -1), ("ALP:giant", 1), ("ALP:bolt", 1)] {
        view.update(cx, |v, cx| {
            v.edit(cx, |deck, _| {
                deck.add_slot(Part::Main, &Slot::Card(card.into()), delta);
                Ok(())
            })
            .unwrap();
            v.save_now(cx);
        });
    }
    let (open, notice) = open_and_notice(&view, cx);
    assert_eq!(open, "newer", "its own saves aren't another app's: {notice}");
    assert_eq!(decks::stems(fixture.library.root()), ["newer"]);
    let saved = fixture.deck_file("newer");
    assert_eq!((saved.count_of(Part::Main, "ALP:bolt"), saved.count_of(Part::Main, "ALP:giant")), (2, 1));
    // A newer version's field holding a float that isn't a number reads
    // back unequal to itself (NaN): still the same file.
    let text = "name = 'Odd'\nrating = nan\nmain = ['1 ALP:bolt']\n";
    fs::write(decks::path(fixture.library.root(), "odd"), text).unwrap();
    for card in ["ALP:bear", "ALP:giant"] {
        view.update(cx, |v, cx| {
            if v.open.as_ref().is_some_and(|open| open.stem == "newer") {
                v.open_deck("odd", cx).unwrap();
            }
            v.add_card(card, Part::Main, cx).unwrap();
            v.save_now(cx);
        });
    }
    let (open, notice) = open_and_notice(&view, cx);
    assert_eq!(open, "odd", "{notice}");
    assert_eq!(decks::stems(fixture.library.root()), ["newer", "odd"]);
    let saved = fixture.deck_file("odd");
    assert_eq!((saved.count_of(Part::Main, "ALP:bear"), saved.count_of(Part::Main, "ALP:giant")), (1, 1));
    assert!(saved.extra["rating"].as_float().is_some_and(f64::is_nan), "kept as it was");
}

/// Play Mode's window as the builder sees it: on the Decks page the
/// builder is drawn; on another page (Home) nothing of it is.
struct Shell {
    builder: Entity<DeckView>,
    decks_shown: bool,
}

impl gpui_kit::Render for Shell {
    fn render(&mut self, _: &mut gpui_kit::Window, _: &mut gpui_kit::Context<Self>) -> impl gpui_kit::IntoElement {
        use gpui_kit::{ParentElement as _, Styled as _};
        gpui_kit::div().size_full().children(self.decks_shown.then(|| self.builder.clone()))
    }
}

/// A [`Shell`] around a second app's builder on the same library,
/// showing the Decks page, with `stem` open.
fn shell(cx: &mut TestAppContext, fixture: &Fixture, stem: &str) -> (gpui_kit::WindowHandle<Shell>, Entity<DeckView>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let library = Library::open(fixture.library.root()).unwrap();
    let window = cx.add_window(|_, cx| Shell { builder: cx.new(|cx| DeckView::new(library, cx)), decks_shown: true });
    let builder = window.update(cx, |shell, _, _| shell.builder.clone()).unwrap();
    // As Play Mode's window owner does: its one close handler asks the
    // builder (`DraftView::on_close_check`, `workspace::drafts`).
    let asked = builder.downgrade();
    window
        .update(cx, |_, window, cx| {
            window.on_window_should_close(cx, move |_, cx| asked.update(cx, |b, cx| b.may_close(cx)).unwrap_or(true));
        })
        .unwrap();
    builder.update(cx, |v, cx| v.open_deck(stem, cx).unwrap());
    cx.run_until_parked();
    (window, builder)
}

/// Play Mode goes to Home, or (`true`) back to the Decks page, there
/// asking the builder for the deck `open` as Home's deck buttons do.
fn go(cx: &mut TestAppContext, window: gpui_kit::WindowHandle<Shell>, decks: bool, open: Option<&str>) {
    window
        .update(cx, |shell, _, cx| {
            shell.decks_shown = decks;
            shell.builder.update(cx, |v, cx| v.want(false, open, cx));
            cx.notify();
        })
        .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_notice_of_edits_kept_apart_stays_until_a_page_has_shown_it(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let other = fixture.library.new_deck("Other").unwrap();
    let (window, b) = shell(cx, &fixture, &stem);
    let notice = |cx: &mut TestAppContext| b.read_with(cx, |v, _| v.notice.clone().unwrap_or_default());
    // A saves. In B the person edits and goes to Home at once; B's
    // autosave runs there and keeps the edit apart, unseen.
    a.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    b.update(cx, |v, cx| v.add_card("ALP:bear", Part::Main, cx).unwrap());
    go(cx, window, false, None);
    cx.executor().advance_clock(SAVE_DELAY + Duration::from_millis(10));
    cx.run_until_parked();
    assert!(b.read_with(cx, |v, _| v.notice_unseen), "saved while Home showed");
    // On Home they click Burn: it opens as A saved it, and says where
    // their edit went.
    go(cx, window, true, Some(&stem));
    assert_eq!(open_and_notice(&b, cx).0, stem);
    assert!(notice(cx).contains("your edits are now the deck \"Burn (your version)\""), "{}", notice(cx));
    // Shown now: the next deck opens without it.
    go(cx, window, true, Some(&other));
    assert_eq!(notice(cx), "");
    // Edited, then another deck clicked on Home right away: the edit is
    // kept apart as the builder leaves Burn, and the deck it opens says so.
    b.update(cx, |v, cx| v.open_deck(&stem, cx).unwrap());
    a.update(cx, |v, cx| {
        v.add_card("ALP:giant", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    b.update(cx, |v, cx| v.add_card("ALP:bear", Part::Main, cx).unwrap());
    go(cx, window, false, None);
    go(cx, window, true, Some(&other));
    assert_eq!(open_and_notice(&b, cx).0, other);
    assert!(notice(cx).contains("your edits are now the deck \"Burn (your version 2)\""), "{}", notice(cx));
}

/// The deleted deck called `name` in the library's archive, and its file.
fn kept(fixture: &Fixture, name: &str) -> Option<DeckFile> {
    let entry = fixture.library.deleted_decks().into_iter().find(|entry| entry.card.as_deref() == Some(name))?;
    let archive = card::archive::Archive::new(fixture.library.root());
    DeckFile::parse(&fs::read_to_string(archive.file_path(&entry)).ok()?).ok()
}

#[gpui_kit::test]
fn closing_with_edits_that_cant_be_saved_waits_once_then_keeps_them_to_restore(cx: &mut TestAppContext) {
    use gpui_kit::VisualTestContext;
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let (window, b) = shell(cx, &fixture, &stem);
    // A saves, and B's edit can't go anywhere: not over A's save, and its
    // own deck can't be written.
    let blocker = block_new_deck(&fixture, "Burn (your version)");
    a.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    b.update(cx, |v, cx| v.add_card("ALP:bear", Part::Main, cx).unwrap());
    let vcx = &mut VisualTestContext::from_window(window.into(), cx);
    // The first close is held, with why and what closing again does.
    assert!(!vcx.simulate_close(), "held");
    let error = b.read_with(vcx, |v, _| v.error.clone().unwrap_or_default());
    assert!(error.contains("Your edits couldn't be saved"), "{error}");
    assert!(error.contains("Close the window again, or Close Anyway"), "{error}");
    assert!(error.contains("\"Burn (unsaved edits)\""), "{error}");
    assert_eq!(deck(&b, vcx).count_of(Part::Main, "ALP:bear"), 1, "still here");
    // The second closes, the edits kept to restore.
    assert!(vcx.simulate_close(), "closes when asked again");
    let saved = kept(&fixture, "Burn (unsaved edits)").expect("in Recently Deleted");
    assert_eq!(saved.count_of(Part::Main, "ALP:bear"), 1);
    assert_eq!(fixture.deck_file(&stem).count_of(Part::Main, "ALP:bear"), 0, "A's save stands");
    drop(blocker);
    // The next Play Mode says so, once.
    let next = view(cx, &fixture);
    let notice = next.read_with(cx, |v, _| v.notice.clone().unwrap_or_default());
    assert!(notice.contains("couldn't be saved when Play Mode last closed"), "{notice}");
    assert!(notice.contains("\"Burn (unsaved edits)\""), "{notice}");
    let again = view(cx, &fixture);
    assert_eq!(again.read_with(cx, |v, _| v.notice.clone()), None);
}

#[gpui_kit::test]
fn a_builder_that_goes_with_edits_that_cant_be_saved_keeps_them_to_restore(cx: &mut TestAppContext) {
    // Its window closed past the builder (⌘W on another page) or the app
    // quit: nothing can wait, so the edits go to Recently Deleted.
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let b = other_app(cx, &fixture, &stem);
    let blocker = block_new_deck(&fixture, "Burn (your version)");
    a.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    b.update(cx, |v, cx| v.add_card("ALP:bear", Part::Main, cx).unwrap());
    // Released on the next flush, as when its window goes.
    drop(b);
    cx.update(|_| {});
    cx.run_until_parked();
    let saved = kept(&fixture, "Burn (unsaved edits)").expect("in Recently Deleted");
    assert_eq!(saved.count_of(Part::Main, "ALP:bear"), 1);
    drop(blocker);
    // Restored, it is a deck of its own, with the edits.
    let id =
        fixture.library.deleted_decks().into_iter().find(|e| e.card.as_deref().is_some_and(|n| n.contains("unsaved")));
    let restored = fixture.library.restore_deck(&id.unwrap().id).unwrap();
    assert_ne!(restored, stem);
    let deck = fixture.deck_file(&restored);
    assert_eq!((deck.name.as_str(), deck.count_of(Part::Main, "ALP:bear")), ("Burn (unsaved edits)", 1));
}

/// Makes the Play library at `root` read-only, folders and all, as a full
/// disk or a locked folder would, until what this returns goes.
#[cfg(unix)]
struct ReadOnly(Vec<std::path::PathBuf>);

#[cfg(unix)]
impl ReadOnly {
    fn library(root: &std::path::Path) -> ReadOnly {
        use std::os::unix::fs::PermissionsExt as _;
        let mut dirs: Vec<_> = walk_dirs(root);
        dirs.sort_by_key(|dir| std::cmp::Reverse(dir.components().count()));
        for dir in &dirs {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o555)).unwrap();
        }
        ReadOnly(dirs)
    }
}

#[cfg(unix)]
fn walk_dirs(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![dir.to_path_buf()];
    for entry in fs::read_dir(dir).unwrap().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            out.extend(walk_dirs(&entry.path()));
        }
    }
    out
}

#[cfg(unix)]
impl Drop for ReadOnly {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt as _;
        for dir in self.0.iter().rev() {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).ok();
        }
    }
}

#[cfg(unix)]
#[gpui_kit::test]
fn edits_that_not_even_the_archive_can_keep_go_to_a_file_the_next_play_mode_names(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (b, stem) = building(cx, &fixture, "Burn");
    b.update(cx, |v, cx| v.add_card("ALP:bear", Part::Main, cx).unwrap());
    // Nothing of the Play library can be written now, its archive neither;
    // Play Mode goes (its window closed past the builder, or a quit).
    let locked = ReadOnly::library(fixture.library.root());
    drop(b);
    cx.update(|_| {});
    cx.run_until_parked();
    drop(locked);
    assert!(fixture.library.deleted_decks().is_empty(), "the archive couldn't be written");
    assert_eq!(fixture.deck_file(&stem).count_of(Part::Main, "ALP:bear"), 0);
    // The next Play Mode says where they are, and the file holds them.
    let next = view(cx, &fixture);
    let notice = next.read_with(cx, |v, _| v.notice.clone().unwrap_or_default());
    assert!(notice.contains("couldn't be kept in the Play library either"), "{notice}");
    let at = notice.split('"').find(|part| part.ends_with(".toml")).expect("the file, in quotes");
    let kept = DeckFile::parse(&fs::read_to_string(at).unwrap()).unwrap();
    assert_eq!((kept.name.as_str(), kept.count_of(Part::Main, "ALP:bear")), ("Burn (unsaved edits)", 1));
    // Once.
    let again = view(cx, &fixture);
    assert_eq!(again.read_with(cx, |v, _| v.notice.clone()), None);
    fs::remove_dir_all(std::path::Path::new(at).parent().unwrap()).unwrap();
}

#[gpui_kit::test]
fn quitting_with_edits_that_cant_be_saved_keeps_them_to_restore(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let b = other_app(cx, &fixture, &stem);
    let blocker = block_new_deck(&fixture, "Burn (your version)");
    a.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    b.update(cx, |v, cx| v.add_card("ALP:bear", Part::Main, cx).unwrap());
    cx.quit();
    let saved = kept(&fixture, "Burn (unsaved edits)").expect("in Recently Deleted");
    assert_eq!(saved.count_of(Part::Main, "ALP:bear"), 1);
    drop(blocker);
    drop(b);
}

/// Makes the deck called `name` impossible to write as a new deck
/// (`project::refuse_writes`) while what this returns lives.
fn block_new_deck(fixture: &Fixture, name: &str) -> card::project::RefusedWrite {
    let root = fixture.library.root();
    card::project::refuse_writes(&decks::path(root, &decks::new_stem(root, name)))
}

#[gpui_kit::test]
fn play_this_deck_plays_the_edits_just_made_or_starts_nothing(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let b = other_app(cx, &fixture, &stem);
    let seen = events(cx, &b);
    let plays = |seen: &Rc<RefCell<Vec<String>>>| -> Vec<String> {
        seen.borrow().iter().filter(|event| event.starts_with("play ")).cloned().collect()
    };
    // A saves meanwhile; B's Play This Deck, its edit not yet saved, saves
    // it as a deck of its own and plays that one: the deck with the edit.
    a.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    b.update(cx, |v, cx| {
        v.add_card("ALP:bear", Part::Main, cx).unwrap();
        v.play(cx).unwrap();
    });
    let (copy, notice) = open_and_notice(&b, cx);
    assert_ne!(copy, stem);
    assert_eq!(plays(&seen), [format!("play {copy}")], "not the deck as A saved it");
    assert_eq!(fixture.deck_file(&copy).count_of(Part::Main, "ALP:bear"), 1);
    assert!(notice.contains("your edits are now the deck \"Burn (your version)\""), "{notice}");
    // Its edits can't be saved at all: no game, and the builder says why.
    seen.borrow_mut().clear();
    let blocker = block_new_deck(&fixture, "Burn (your version 2)");
    a.update(cx, |v, cx| {
        v.open_deck(&copy, cx).unwrap();
        v.add_card("ALP:giant", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    let err = b.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        let err = format!("{:#}", v.play(cx).unwrap_err());
        // Shown as the button shows it.
        v.error = Some(err.clone());
        err
    });
    // The poll, finding A's save, tries again and fails again: what the
    // builder says stays.
    b.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    assert_eq!(b.read_with(cx, |v, _| v.error.clone()), Some(err.clone()));
    assert_eq!(plays(&seen), Vec::<String>::new(), "no game started");
    assert!(err.starts_with("No game was started: your edits couldn't be saved"), "{err}");
    assert!(err.contains("They are still in this window"), "{err}");
    b.read_with(cx, |v, _| {
        assert!(v.page == Page::Builder && v.open.as_ref().unwrap().deck.count_of(Part::Main, "ALP:bolt") == 1)
    });
    // Once they can be, Play This Deck plays them.
    drop(blocker);
    b.update(cx, |v, cx| v.play(cx).unwrap());
    let (third, _) = open_and_notice(&b, cx);
    assert_eq!(plays(&seen), [format!("play {third}")]);
    assert_eq!(fixture.deck_file(&third).count_of(Part::Main, "ALP:bolt"), 1);
}

#[gpui_kit::test]
fn play_this_deck_hands_its_word_to_new_game_and_keeps_it_until_drawn_there(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let other = fixture.library.new_deck("Other").unwrap();
    let b = other_app(cx, &fixture, &stem);
    let told = Rc::new(RefCell::new(Vec::new()));
    let seen = told.clone();
    cx.update(|cx| {
        cx.subscribe(&b, move |_, event: &DeckEvent, _| {
            if let DeckEvent::Play(stem, told) = event {
                seen.borrow_mut().push((stem.clone(), told.clone()));
            }
        })
        .detach()
    });
    a.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    b.update(cx, |v, cx| {
        v.add_card("ALP:bear", Part::Main, cx).unwrap();
        v.play(cx).unwrap();
    });
    let (played, word) = told.borrow_mut().pop().unwrap();
    let word = word.expect("what saving did, for New Game");
    assert_eq!(played, "burn_your_version");
    assert!(word.line.contains("your edits are now the deck \"Burn (your version)\""), "{}", word.line);
    // Not drawn on New Game: the builder keeps saying it.
    b.update(cx, |v, cx| v.want(false, Some(&other), cx));
    assert!(b.read_with(cx, |v, _| v.notice.clone()).is_some_and(|n| n.contains("Burn (your version)")));
    // Drawn there: seen.
    word.mark_shown();
    b.update(cx, |v, cx| v.want(false, Some(&stem), cx));
    assert_eq!(b.read_with(cx, |v, _| v.notice.clone()), None);
    // A plain Play This Deck has nothing to hand on.
    b.update(cx, |v, cx| v.play(cx).unwrap());
    assert!(told.borrow_mut().pop().unwrap().1.is_none());
}

#[gpui_kit::test]
fn a_deck_deleted_or_broken_elsewhere_is_never_written_without_an_edit_here(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    a.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.save_now(cx);
    });
    let file = decks::path(fixture.library.root(), &stem);
    // Deleted in A while B shows it: B looks, says so, and leaves it deleted.
    let b = other_app(cx, &fixture, &stem);
    a.update(cx, |v, cx| v.deck_action(&stem, DeckAction::Delete, cx).unwrap());
    b.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    let (_, notice) = open_and_notice(&b, cx);
    b.update(cx, |v, cx| v.show_decks(cx));
    settle(cx);
    assert!(!file.exists(), "B wrote it again");
    assert!(notice.contains("Burn was deleted in another window or app"), "{notice}");
    b.read_with(cx, |v, _| {
        assert!(v.decks.iter().all(|deck| deck.stem != stem));
        assert_eq!(v.deleted.len(), 1, "in Recently Deleted, to restore");
    });
    // Or Restore, right in the builder: the deck as it was, open again.
    let b = {
        a.update(cx, |v, cx| {
            let id = v.deleted[0].id.clone();
            v.restore(&id, cx).unwrap();
        });
        other_app(cx, &fixture, &stem)
    };
    a.update(cx, |v, cx| v.deck_action(&stem, DeckAction::Delete, cx).unwrap());
    b.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    b.update(cx, |v, cx| {
        assert_eq!(v.open.as_ref().unwrap().gone, Some(super::Gone::Deleted));
        v.restore_open(cx).unwrap();
        assert_eq!(v.open.as_ref().unwrap().stem, stem);
        assert_eq!(v.open.as_ref().unwrap().gone, None);
        assert_eq!(v.notice.as_deref(), Some("Restored Burn."));
    });
    assert_eq!(fixture.deck_file(&stem).count_of(Part::Main, "ALP:bolt"), 1);
    b.update(cx, |v, cx| v.show_decks(cx));

    // A file that doesn't read (half edited by hand) is left alone too...
    let stem = fixture.library.new_deck("Fire").unwrap();
    let file = decks::path(fixture.library.root(), &stem);
    let (b, c) = (other_app(cx, &fixture, &stem), other_app(cx, &fixture, &stem));
    std::thread::sleep(Duration::from_millis(20));
    fs::write(&file, "main = [").unwrap();
    for view in [&b, &c] {
        view.update(cx, |v, cx| v.poll_now(cx));
        cx.run_until_parked();
        let (_, notice) = open_and_notice(view, cx);
        assert!(notice.contains("Fire's file no longer reads (being edited by hand?)"), "{notice}");
    }
    b.update(cx, |v, cx| v.show_decks(cx));
    settle(cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), "main = [", "B wrote over it");
    // ...and read again once it does, the hand edit kept.
    let fixed = "name = 'Fire'\nmain = ['2 ALP:bear']\n";
    std::thread::sleep(Duration::from_millis(20));
    fs::write(&file, fixed).unwrap();
    c.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    settle(cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), fixed, "C wrote over the hand edit");
    assert_eq!(deck(&c, cx).count_of(Part::Main, "ALP:bear"), 2, "read again");
    c.update(cx, |v, cx| v.show_decks(cx));
    settle(cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), fixed);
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
        // Resolved as the library resolves a set's folder: `C:\…` on
        // Windows, where `Path::canonicalize` would give `\\?\C:\…`.
        let bolt = card::platform::canonical(&fixture.dir.path().join("Alpha/card/bolt.toml")).unwrap();
        assert_eq!(v.card_file("ALP:bolt").unwrap(), bolt);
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
fn every_card_is_drawn_from_its_own_sets_folder_and_settings(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    // Beta in the pool too, with a basic Mountain of its own.
    let beta = fixture.dir.path().join("Beta");
    fs::write(beta.join("card/mountain.toml"), "name='Mountain'\ntype_line='Basic Land — Mountain'").unwrap();
    let (mut sets, _) = fixture.library.sets();
    sets.set_constructed("BET", true);
    fixture.library.save_sets(&sets).unwrap();
    let (view, _) = building(cx, &fixture, "Birds");
    // As the library resolves them (`C:\…` on Windows, not `\\?\C:\…`).
    let canonical = |path: &std::path::Path| card::platform::canonical(path).unwrap();
    let (alpha, beta) = (canonical(&fixture.dir.path().join("Alpha")), canonical(&beta));
    view.update(cx, |v, cx| {
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.add_card("BET:owl", Part::Main, cx).unwrap();
        for basic in [0, 3] {
            v.act(&Target::Stack(Part::Main, Slot::Basic(basic)), CardAction::AddOne, cx).unwrap();
        }
        // Bolt and the plain Plains are drawn with Alpha (the first set);
        // the Owl and Beta's own Mountain with Beta.
        let expected = |name: &str| match name {
            "Bolt" | "Plains" => (alpha.clone(), "ALP"),
            "Owl" | "Mountain" => (beta.clone(), "BET"),
            other => panic!("{other} isn't in this deck"),
        };
        let check = |v: &DeckView, slot: &Slot, place: &str| {
            let (card, look) = v.slot_card(slot).unwrap();
            assert_eq!((look.root, look.meta.code.as_str()), expected(&card.name), "{} in {place}", card.name);
        };
        for key in ["ALP:bolt", "BET:owl"] {
            check(v, &Shown::Pool(key.into()).slot(), "the pool");
        }
        let layout = v.open.as_ref().unwrap().deck.shown_layout(&v.pool.cards);
        assert_eq!(layout.main.columns.iter().flatten().count(), 4);
        for slot in layout.main.columns.iter().flatten() {
            check(v, slot, "the deck area");
        }
        v.draw_seven();
        for slot in v.hand.clone() {
            check(v, &slot, "the sample hand");
        }
        v.hover = Some(Shown::Stack(Part::Main, Slot::Basic(3)));
        check(v, &v.hover.clone().unwrap().slot(), "the preview");
    });
}

#[gpui_kit::test]
fn a_cards_set_code_shows_only_while_the_pool_has_several_sets(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, _) = building(cx, &fixture, "Birds");
    let bolt = Slot::Card("ALP:bolt".into());
    view.update(cx, |v, _| assert_eq!(v.set_tag(&bolt), None, "one set: nothing to tell apart"));
    let (mut sets, _) = fixture.library.sets();
    sets.set_constructed("BET", true);
    fixture.library.save_sets(&sets).unwrap();
    view.update(cx, |v, cx| v.poll_now(cx));
    cx.run_until_parked();
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert_eq!(v.set_tag(&bolt), Some("ALP"));
        assert_eq!(v.set_tag(&Slot::Card("BET:owl".into())), Some("BET"));
        assert_eq!(v.set_tag(&Slot::Basic(3)), None, "an added basic is no set's");
    });
}

#[gpui_kit::test]
fn a_deck_without_spells_names_no_colors_and_one_of_colorless_spells_says_so(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let alpha = fixture.dir.path().join("Alpha");
    fs::write(alpha.join("card/rune.toml"), "name='Rune'\nmana_cost='{2}'\ntype_line='Artifact'").unwrap();
    for (stem, main) in
        [("empty", ""), ("lands", "\"4 ALP:peak\""), ("robots", "\"4 ALP:rune\""), ("burn", "\"4 ALP:bolt\"")]
    {
        let text = format!("name = \"{stem}\"\nmain = [{main}]\n");
        fs::write(decks::path(fixture.library.root(), stem), text).unwrap();
    }
    fs::write(decks::path(fixture.library.root(), "broken"), "main = [").unwrap();
    let view = view(cx, &fixture);
    view.update(cx, |v, _| {
        v.refresh_decks();
        let note = |stem: &str| super::list::color_note(v.decks.iter().find(|d| d.stem == stem).unwrap());
        assert_eq!(note("empty"), None, "an empty deck has no colors to name");
        assert_eq!(note("lands"), None, "nor has a deck of lands alone");
        assert_eq!(note("robots"), Some("Colorless"));
        assert_eq!(note("burn"), None, "its red dot says it");
        assert_eq!(note("broken"), None, "its error says why");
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
