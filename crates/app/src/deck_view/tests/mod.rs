// Not `super::*`: its `gpui_kit::*` would make `#[test]` gpui's own.
use super::area::Drag;
use super::area::PoolDrag;
use super::menu::{CardAction, Target};
use super::{DeckEvent, DeckView, SAVE_DELAY, Shown};
use card::decks::{self, DeckFile, Part, Slot, Sort, Spread, To};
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
            Candidate { path: root, name: name.into(), code: code.into() }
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
        // One collection, named by hand so its sets can change under its name.
        library.new_collection(&["ALP".to_owned()], Some("Mixed")).unwrap();
        Fixture { dir, library }
    }

    fn deck_file(&self, stem: &str) -> DeckFile {
        self.library.deck(stem).unwrap()
    }

    fn messages(&self) -> Vec<String> {
        all_commits(&self.library).into_iter().map(|commit| commit.entry.message).collect()
    }
}

/// The library's commits, newest first: each collection's, then its own.
pub(crate) fn all_commits(library: &card::play::Library) -> Vec<card::history::Commit> {
    let mut log = Vec::new();
    for collection in library.collections().0.list {
        log.extend(library.collection_history(&collection.folder).unwrap().lock().unwrap().log(0, 50).unwrap());
    }
    log.extend(library.history().unwrap().log(0, 50).unwrap());
    log
}

/// The preview of the deck `key`, its cards read.
fn view(cx: &mut TestAppContext, fixture: &Fixture, key: &str) -> Entity<DeckView> {
    let library = fixture.library.clone();
    let view = cx.new(|cx| DeckView::new(library, key, cx));
    cx.run_until_parked();
    view
}

/// A preview of a new deck called `name`, in the collection Mixed.
fn building(cx: &mut TestAppContext, fixture: &Fixture, name: &str) -> (Entity<DeckView>, String) {
    let key = fixture.library.new_deck("Mixed", name).unwrap();
    (view(cx, fixture, &key), key)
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
                DeckEvent::Rekeyed(old, new) => format!("rekeyed {old} {new}"),
                DeckEvent::AddMagicSet { code, .. } => format!("add {code}"),
                DeckEvent::CopyTo(deck, cards) => format!("copy {} to {deck}", cards.len()),
                DeckEvent::FindSets(names) => format!("find {}", names.join(", ")),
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
fn cards_are_added_by_double_click_drag_and_menu(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (view, stem) = building(cx, &fixture, "Burn");
    view.update(cx, |v, cx| {
        assert!(v.pool.get("ALP:bolt").is_some());
        assert!(v.pool.get("BET:owl").is_none(), "only the format's sets");
        // From the overview's menu: one to the main deck.
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        v.add_card("ALP:bolt", Part::Main, cx).unwrap();
        // A drag from the overview to the main deck's first column.
        let drag =
            PoolDrag { keys: std::rc::Rc::new(["ALP:bear".to_owned()]), cards: Vec::new(), grab: Default::default() };
        v.drop_pool(&drag, Part::Main, To::Column(0, 0), cx).unwrap();
        // The overview's Decks ▸ Sideboard.
        v.add_card("ALP:giant", Part::Sideboard, cx).unwrap();
        let _ = &stem;
        let open = &v.open.as_ref().unwrap().deck;
        assert_eq!(open.count_of(Part::Main, "ALP:bolt"), 2);
        assert_eq!(open.count_of(Part::Main, "ALP:bear"), 1);
        assert_eq!(open.count_of(Part::Sideboard, "ALP:giant"), 1);
        // Bolt's two copies are two cards.
        let layout = open.shown_layout(&v.pool.cards);
        let drawn: Vec<&Slot> = layout.main.columns.iter().flatten().collect();
        assert_eq!(drawn.iter().filter(|s| ***s == Slot::Card("ALP:bolt".into())).count(), 2);
        assert_eq!(open.stack_count(Part::Main, &Slot::Card("ALP:bolt".into())), 2);
        assert_eq!(layout.main.sort, Sort::Custom, "the drag landed where it was dropped");
        assert_eq!(layout.main.columns[0][0], Slot::Card("ALP:bear".into()));
        // The card's menu.
        let labels = |v: &DeckView, target: &Target| {
            v.menu_items(target).into_iter().flatten().map(|(label, _)| label).collect::<Vec<_>>()
        };
        let bolt = Target { part: Part::Main, slot: Slot::Card("ALP:bolt".into()), nth: 0 };
        assert_eq!(
            labels(v, &bolt),
            [
                "Edit Card",
                "Add Copy",
                "Add up to 4 copies",
                "Remove This Copy",
                "Remove All Copies",
                "Move One to Sideboard",
                "Move All to Sideboard",
                "Move One to Cards of Interest",
                "Move All to Cards of Interest",
                "Select All Copies",
                "Copy",
                "Cut"
            ]
        );
        assert_eq!(
            labels(v, &Target { part: Part::Main, slot: Slot::Basic(3), nth: 0 }),
            [
                "Edit Card",
                "Add Copy",
                "Add up to 4 copies",
                "Remove This Copy",
                "Remove All Copies",
                "Move to Sideboard",
                "Move to Cards of Interest",
                "Select All Copies",
                "Copy",
                "Cut"
            ]
        );
        v.act(&bolt, CardAction::AddCopy, cx).unwrap();
        v.act(&bolt, CardAction::RemoveCopy, cx).unwrap();
        assert_eq!(deck_count(v, Part::Main, "ALP:bolt"), 2);
        // One copy out.
        let back = Drag {
            owner: stem.clone(),
            from: Some(Part::Main),
            slot: Slot::Card("ALP:bolt".into()),
            nth: 0,
            with: Default::default(),
            grab: Default::default(),
        };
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
        let main = Target { part: Part::Main, slot: bolt.clone(), nth: 0 };
        v.act(&main, CardAction::MoveOne(Part::Sideboard), cx).unwrap();
        assert_eq!((deck_count(v, Part::Main, "ALP:bolt"), deck_count(v, Part::Sideboard, "ALP:bolt")), (3, 1));
        // A drag to the sideboard's new column moves one more.
        let drag = Drag {
            owner: stem.clone(),
            from: Some(Part::Main),
            slot: bolt.clone(),
            nth: 0,
            with: Default::default(),
            grab: Default::default(),
        };
        v.drop_on(&drag, Part::Sideboard, To::Column(1, 0), cx).unwrap();
        assert_eq!((deck_count(v, Part::Main, "ALP:bolt"), deck_count(v, Part::Sideboard, "ALP:bolt")), (2, 2));
        v.act(&Target { part: Part::Sideboard, slot: bolt.clone(), nth: 0 }, CardAction::MoveAll(Part::Main), cx)
            .unwrap();
        assert_eq!((deck_count(v, Part::Main, "ALP:bolt"), deck_count(v, Part::Sideboard, "ALP:bolt")), (4, 0));
        // To the cards of interest and back, by the menu and a drag.
        v.act(&main, CardAction::MoveOne(Part::Interest), cx).unwrap();
        assert_eq!(deck_count(v, Part::Interest, "ALP:bolt"), 1);
        let drag = Drag {
            owner: stem.clone(),
            from: Some(Part::Interest),
            slot: bolt.clone(),
            nth: 0,
            with: Default::default(),
            grab: Default::default(),
        };
        v.drop_on(&drag, Part::Main, To::Own(None), cx).unwrap();
        assert_eq!((deck_count(v, Part::Main, "ALP:bolt"), deck_count(v, Part::Interest, "ALP:bolt")), (4, 0));
        // An added basic moves to the sideboard as a card does.
        v.act(&Target { part: Part::Main, slot: Slot::Basic(3), nth: 0 }, CardAction::AddCopy, cx).unwrap();
        let basic = Drag {
            owner: stem.clone(),
            from: Some(Part::Main),
            slot: Slot::Basic(3),
            nth: 0,
            with: Default::default(),
            grab: Default::default(),
        };
        v.drop_on(&basic, Part::Sideboard, To::Own(None), cx).unwrap();
        let open = &v.open.as_ref().unwrap().deck;
        assert_eq!((open.basics.mountain, open.side_basics.mountain), (0, 1));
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
        v.arrange(Part::Main, Some(Sort::Color), None, cx).unwrap();
        let layout = v.open.as_ref().unwrap().deck.shown_layout(&v.pool.cards);
        assert_eq!(layout.main.sort, Sort::Color);
        // Red (bolt, giant), green (bear), lands (peak).
        assert_eq!(layout.main.columns.len(), 3);
        // Giant to an empty column at the end.
        let drag = Drag {
            owner: stem.clone(),
            from: Some(Part::Main),
            slot: Slot::Card("ALP:giant".into()),
            nth: 0,
            with: Default::default(),
            grab: Default::default(),
        };
        v.drop_on(&drag, Part::Main, To::Column(3, 0), cx).unwrap();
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
    view(cx, fixture, stem)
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
        let plains = Target { part: Part::Main, slot: Slot::Basic(0), nth: 0 };
        v.act(&plains, CardAction::AddCopy, cx).unwrap();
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
    let window =
        cx.add_window(|_, cx| Shell { builder: cx.new(|cx| DeckView::new(library, stem, cx)), decks_shown: true });
    let builder = window.update(cx, |shell, _, _| shell.builder.clone()).unwrap();
    // As Play Mode's window owner does: its one close handler asks the
    // builder (`DraftView::on_close_check`, `workspace::drafts`).
    let asked = builder.downgrade();
    window
        .update(cx, |_, window, cx| {
            window.on_window_should_close(cx, move |_, cx| asked.update(cx, |b, cx| b.may_close(cx)).unwrap_or(true));
        })
        .unwrap();
    cx.run_until_parked();
    (window, builder)
}

/// Play Mode goes to Home, or (`true`) back to the Decks page, there
/// asking the builder for the deck `open` as Home's deck buttons do.
fn go(cx: &mut TestAppContext, window: gpui_kit::WindowHandle<Shell>, decks: bool, open: Option<&str>) {
    window
        .update(cx, |shell, _, cx| {
            shell.decks_shown = decks;
            if let Some(open) = open {
                shell.builder.update(cx, |v, cx| v.open_deck(open, cx).unwrap());
            }
            cx.notify();
        })
        .unwrap();
    cx.run_until_parked();
}

/// Makes the deck called `name` impossible to write as a new deck
/// (`project::refuse_writes`) while what this returns lives.
fn block_new_deck(fixture: &Fixture, name: &str) -> card::project::RefusedWrite {
    let root = fixture.library.collection_dir("Mixed");
    card::project::refuse_writes(&decks::path(&root, &card::play::deck_stem_for(&root, "", name, None)))
}

/// A second app on the same Play library, with its own `Library`, with the
/// deck `stem` open in its builder. Its window is never drawn, so it never
/// polls: a window left behind another, or one whose poll hasn't come
/// round yet.
fn other_app(cx: &mut TestAppContext, fixture: &Fixture, stem: &str) -> Entity<DeckView> {
    let library = Library::open(fixture.library.root()).unwrap();
    let view = cx.new(|cx| DeckView::new(library, stem, cx));
    cx.run_until_parked();
    view
}

/// The open deck's stem and the notice of `view`.
fn open_and_notice(view: &Entity<DeckView>, cx: &mut TestAppContext) -> (String, String) {
    view.read_with(cx, |v, _| (v.open.as_ref().unwrap().stem.clone(), v.notice.clone().unwrap_or_default()))
}

mod closing;
mod copies;
mod drops;
mod duplicate;
mod empty;
mod expand;
mod grid;
mod hover;
mod lands;
mod layout;
mod piles;
mod playing;
mod quick_add;
mod rows;
mod saving;
mod select;
mod undo;
mod view;
mod window;
