//! Every reason a draft, Sealed or Arena can't start, in the Draft Lobby,
//! clicked as a person would.
use super::*;
// `super::*` brings in gpui's `test` macro; `#[test]` must stay the built-in one.
use crate::draft_view::sets::Play;
use crate::draft_view::tests::sample_copy;
use card::print_run::{self, Folder};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, VisualTestContext, WindowHandle, px, size};
use std::cell::RefCell;
use std::fs;
use std::prelude::v1::test;
use std::rc::Rc;

type Told = Rc<RefCell<Vec<(Option<PathBuf>, EditorTask)>>>;

struct Open {
    window: WindowHandle<DraftView>,
    cx: VisualTestContext,
    /// What its buttons asked an editor for.
    told: Told,
    _library: tempfile::TempDir,
}

/// Play Mode knowing the sets at `known` and drafting in `root`.
fn open(root: Option<&Path>, known: &[&Path], cx: &mut TestAppContext) -> Open {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let library = tempfile::tempdir().unwrap();
    let candidates: Vec<_> =
        known.iter().flat_map(|root| crate::play_library::candidates_from(Some(root), &[], None)).collect();
    let play = Play::open(Some(library.path().join("play")), &candidates, vec![]);
    let root = root.map(Path::to_path_buf);
    let window = cx.add_window(|_, cx| {
        let mut view = DraftView::play_mode(None, play, cx);
        view.use_set(root, cx);
        view
    });
    let told = Told::default();
    let entity = window.root(cx).unwrap();
    cx.update(|cx| {
        let told = told.clone();
        cx.subscribe(&entity, move |_, event: &DraftEvent, _| {
            if let DraftEvent::Editor(root, task) = event {
                told.borrow_mut().push((root.clone(), task.clone()));
            }
        })
        .detach();
    });
    let vcx = VisualTestContext::from_window(window.into(), cx);
    vcx.simulate_resize(size(px(1400.), px(1000.)));
    Open { window, cx: vcx, told, _library: library }
}

impl Open {
    fn setup(&mut self, format: Format) {
        self.window.update(&mut self.cx, |v, _, cx| v.choose_format(format, cx)).unwrap();
        self.draw();
    }
    fn draw(&mut self) {
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.render_frame(cx));
    }
    fn click(&mut self, id: impl Into<ElementId>) {
        self.draw();
        self.cx.update(|window, cx| window.click(id, cx));
        self.draw();
    }
    fn shown(&mut self, id: impl Into<ElementId>) -> bool {
        self.cx.update(|window, _| window.try_find(id).is_some())
    }
    fn read<T>(&mut self, f: impl FnOnce(&DraftView) -> T) -> T {
        self.window.update(&mut self.cx, |v, _, _| f(v)).unwrap()
    }
    fn reasons(&mut self) -> Vec<String> {
        self.read(|v| v.blocked.reasons.iter().map(Blocker::what).collect())
    }
    /// The set's files changed on disk, as the watcher says.
    fn changed(&mut self, path: &Path) {
        let paths = [path.to_path_buf()].into();
        self.window.update(&mut self.cx, |v, _, cx| v.files_changed(&paths, None, true, cx)).unwrap();
        self.draw();
    }
    fn asked(&self) -> Option<EditorTask> {
        self.told.borrow().last().map(|(_, task)| task.clone())
    }
    /// Start shows exactly when nothing is in the way, and never both ways.
    fn starts(&mut self) -> bool {
        self.draw();
        let (start, blocked) = (self.shown("start"), self.shown("start-blocked"));
        assert_ne!(start, blocked, "one Start, able or grayed out");
        assert_eq!(start, self.read(|v| v.blocked.reasons.is_empty() && v.preview.is_some()));
        assert!(self.read(|v| v.error.is_none()));
        start
    }
}

const FORMATS: [Format; 3] = [Format::Booster, Format::Sealed, Format::Arena];

#[gpui_kit::test]
fn with_no_set_every_format_says_so_and_how_to_get_one(cx: &mut TestAppContext) {
    let mut play = open(None, &[], cx);
    for format in FORMATS {
        play.setup(format);
        assert!(play.shown("start-blocked") && !play.shown("start"));
        // Grayed out: a click does nothing.
        play.click("start-blocked");
        assert!(play.read(|v| v.current.is_none() && v.error.is_none()));
    }
    assert!(play.read(|v| v.no_set_says()).starts_with("Play Mode has no set"));
    play.click("open-a-set");
    assert_eq!(play.asked(), Some(EditorTask::OpenSet));
    play.click("add-magic-set");
    assert_eq!(play.asked(), Some(EditorTask::AddMagicSet));
}

#[gpui_kit::test]
fn a_known_set_is_picked_and_a_missing_one_explained(cx: &mut TestAppContext) {
    let (here, gone) = (sample_copy(&["draft-night"]), tempfile::tempdir().unwrap());
    let text = "name='Norrsken'\ncode='NOR'";
    fs::write(gone.path().join("set.toml"), text).unwrap();
    let mut play = open(None, &[here.path(), gone.path()], cx);
    play.setup(Format::Sealed);
    assert_eq!(play.read(|v| v.no_set_says()), "No set is chosen. Pick the one to play above.");
    assert!(!play.shown("find-missing-set") && !play.shown("open-a-set"));
    play.click(("limited-set", 0usize));
    assert!(play.starts());

    // Its folder goes: grayed out in the list, with why and what to do.
    gone.close().unwrap();
    play.window
        .update(&mut play.cx, |v, _, cx| {
            v.navigate(Page::History);
            cx.notify();
        })
        .unwrap();
    play.draw();
    play.click("find-missing-set");
    assert_eq!(play.asked(), Some(EditorTask::OpenSet));
}

#[gpui_kit::test]
fn a_set_without_boosters_offers_them_and_starts_once_they_are_made(cx: &mut TestAppContext) {
    let set = sample_copy(&[]);
    fs::remove_dir_all(set.path().join("print runs")).unwrap();
    let mut play = open(Some(set.path()), &[set.path()], cx);
    for format in FORMATS {
        play.setup(format);
        assert!(!play.starts(), "{format:?}");
        assert_eq!(play.read(|v| v.blocked.reasons.clone()), [Blocker::NoPrintRuns]);
    }
    play.click(("fix", 0usize));
    let root = play.read(|v| v.root.clone());
    assert_eq!(play.told.borrow().last(), Some(&(Some(root.clone()), EditorTask::NewBoosters)));
    // Without packs there are quick random decks to play.
    play.click("instead-quick");
    assert_eq!(play.read(|v| v.page), Page::Game);

    // The boosters are made in the editor: the page follows by itself.
    play.setup(Format::Booster);
    let fresh = sample_copy(&["draft-night"]);
    fs::rename(fresh.path().join("print runs"), root.join("print runs")).unwrap();
    fs::create_dir_all(root.join("boosters")).unwrap();
    let file = print_run::path(&root, Folder::Boosters, "draft-night");
    fs::copy(print_run::path(fresh.path(), Folder::Boosters, "draft-night"), &file).unwrap();
    play.changed(&file);
    assert!(play.starts());
    assert_eq!(play.read(|v| v.selected.clone()), Some(("draft-night".into(), true)));
    play.click("start");
    assert!(play.read(|v| v.current.is_some()));
}

#[gpui_kit::test]
fn a_set_with_no_cards_or_that_is_gone_leads_to_the_editor(cx: &mut TestAppContext) {
    let set = tempfile::tempdir().unwrap();
    fs::write(set.path().join("set.toml"), "name='New'\ncode='NEW'").unwrap();
    let mut play = open(Some(set.path()), &[set.path()], cx);
    play.setup(Format::Booster);
    assert!(!play.starts());
    let reasons = play.reasons();
    assert_eq!(reasons[0], "The set has no cards yet.");
    assert_eq!(reasons.len(), 2, "no boosters either: {reasons:?}");
    assert!(!play.shown("instead-quick"), "no random deck of no cards");
    assert!(play.shown("nothing-to-play"), "said, not left out");
    play.click(("fix", 0usize));
    assert_eq!(play.asked(), Some(EditorTask::SetPage));
    play.click(("fix", 1usize));
    assert_eq!(play.asked(), Some(EditorTask::NewBoosters));

    fs::remove_file(set.path().join("set.toml")).unwrap();
    play.changed(&set.path().join("set.toml"));
    assert!(!play.starts());
    assert_eq!(play.read(|v| v.blocked.reasons.clone()), [Blocker::SetGone]);
    play.click(("fix", 0usize));
    assert_eq!(play.asked(), Some(EditorTask::OpenSet));
}

#[gpui_kit::test]
fn print_runs_too_small_say_each_rarity_once_with_one_button(cx: &mut TestAppContext) {
    let set = sample_copy(&["draft-night"]);
    let root = set.path();
    // Runs of a few copies each: written by hand, never generated.
    for (stem, rarity, slot) in [("rare-sheet", "rare", 2), ("uncommon-sheet", "uncommon", 3)] {
        let cards = print_run::generate::set_cards(root);
        let named = |c: &&print_run::SetCard| c.card.rarity().name() == rarity;
        let some: Vec<String> = cards.iter().filter(named).take(slot).map(|c| format!("'{}'", c.name)).collect();
        let text = format!("kind='print-run'\nname='{stem}'\n[sheet]\norder='list'\ncards=[{}]", some.join(","));
        fs::write(print_run::run_path(root, stem), text).unwrap();
    }
    let mut play = open(Some(root), &[root], cx);
    play.setup(Format::Booster);
    assert!(!play.starts());
    let reasons = play.reasons();
    assert_eq!(reasons.len(), 2, "{reasons:?}");
    assert!(reasons[0].starts_with("Too few rares and mythics: a Booster draft opens 24 packs"), "{reasons:?}");
    assert!(reasons[1].contains("needs 72 copies") && reasons[1].contains("has 3"), "{reasons:?}");
    // The same answer to both: one button, after the last.
    assert!(play.shown(("fix", 0usize)) && !play.shown(("fix", 1usize)));
    play.click(("fix", 0usize));
    let file = print_run::path(&play.read(|v| v.root.clone()), Folder::Boosters, "draft-night");
    assert_eq!(play.asked(), Some(EditorTask::SizeRuns(file, 24)));

    // Meanwhile: named as what they are, and chosen only by a click.
    let offered = play.read(|v| v.blocked.instead.iter().map(|i| v.instead_label(i)).collect::<Vec<_>>());
    assert!(offered.contains(&"Arena".to_owned()), "{offered:?}");
    let arena = offered.iter().position(|label| label == "Arena").unwrap();
    assert_eq!(play.read(|v| v.format), Format::Booster);
    play.click(("instead", arena));
    assert_eq!(play.read(|v| v.format), Format::Arena);
    assert!(play.starts());
    play.click("start");
    assert_eq!(play.read(|v| v.current.as_ref().map(|d| d.deal.format)), Some(Format::Arena));
}

#[gpui_kit::test]
fn a_small_pile_starts_in_smaller_packs_when_the_person_says_so(cx: &mut TestAppContext) {
    let set = sample_copy(&[]);
    let root = set.path();
    fs::remove_dir_all(root.join("print runs")).unwrap();
    fs::create_dir(root.join("print runs")).unwrap();
    let card = &print_run::card_names(root)[0];
    let text = format!("kind='print-run'\n[sheet]\norder='list'\ncards=['240 {card}']");
    fs::write(print_run::run_path(root, "small"), text).unwrap();
    let mut play = open(Some(root), &[root], cx);
    play.setup(Format::Booster);
    assert!(!play.starts());
    assert!(play.reasons()[0].contains("needs 360 copies. The set's print runs have 240"), "{:?}", play.reasons());
    assert_eq!(play.read(|v| v.size), 15, "never changed by itself");
    let label = play.read(|v| v.instead_label(&v.blocked.instead[0]));
    assert_eq!(label, "Booster draft with 9-card packs");
    play.click(("instead", 0usize));
    assert!(play.starts());
    assert_eq!(play.read(|v| (v.format, v.size)), (Format::Booster, 9));
    // The size buttons above say the same, and lead back.
    play.click(("size", 16usize));
    assert!(!play.starts());
}

#[gpui_kit::test]
fn a_broken_booster_file_opens_and_all_the_print_runs_play_meanwhile(cx: &mut TestAppContext) {
    let set = sample_copy(&["draft-night"]);
    let root = set.path();
    let file = print_run::path(root, Folder::Boosters, "draft-night");
    let good = fs::read_to_string(&file).unwrap();
    fs::write(&file, "kind=").unwrap();
    let mut play = open(Some(root), &[root], cx);
    play.setup(Format::Sealed);
    assert!(!play.starts());
    assert_eq!(
        play.reasons(),
        ["The booster file draft-night can't be read: line 1: “kind” has no value after its “=”."]
    );
    let real = print_run::path(&play.read(|v| v.root.clone()), Folder::Boosters, "draft-night");
    play.click(("fix", 0usize));
    assert_eq!(play.asked(), Some(EditorTask::Open(real.clone(), Some(1))));
    let label = play.read(|v| v.instead_label(&v.blocked.instead[0]));
    assert!(label.starts_with("Sealed from all the print runs"), "{label}");
    play.click(("instead", 0usize));
    assert!(play.starts());
    assert!(play.shown(("source", 0usize)), "the way back to the booster file");
    fs::write(&file, good).unwrap();
    play.click(("source", 0usize));
    assert!(play.starts());
}

/// Every reason there is, each with the button to where it is put right.
/// Which reason a set has is `card::draft::why`'s, and tested there.
#[gpui_kit::test]
fn every_reason_has_its_button(cx: &mut TestAppContext) {
    use card::draft::why::{File, Packs};
    use card::print_run::{boosters::Slot, trouble::Trouble};
    let set = sample_copy(&["draft-night"]);
    let mut play = open(Some(set.path()), &[set.path()], cx);
    play.setup(Format::Booster);
    let root = play.read(|v| v.root.clone());
    let file =
        |folder: Folder, name: &str| File { path: print_run::path(&root, folder, name), name: name.into(), folder };
    let (night, sheet) = (file(Folder::Boosters, "draft-night"), file(Folder::Runs, "rare-sheet"));
    let (settings, card) = (root.join("set.toml"), root.join("card/bear.toml"));
    let trouble = Trouble { line: Some(7), what: "“kind” has no value after its “=”".into() };
    let cards = vec!["Bear".to_owned()];
    let packs = Packs { count: 24, size: 15, format: Format::Booster };
    let (slot, runs) = (Slot::Common, "common-sheet-a".to_owned());
    let run = |in_set, sizes| Blocker::NoRunForSlot { file: night.clone(), slot, each: 10, packs, in_set, sizes };
    let few = |in_set, sizes| {
        let (file, runs) = (night.clone(), runs.clone());
        Blocker::TooFew { file, slot, runs, have: 3, each: 10, packs, in_set, sizes }
    };
    let out = |sizes| Blocker::RunsOut { file: night.clone(), first_short: 9, has: 100, packs, sizes };
    let open_night = EditorTask::Open(night.path.clone(), None);
    let open_sheet = EditorTask::Open(sheet.path.clone(), None);
    let size = EditorTask::SizeRuns(night.path.clone(), 24);
    let reasons = [
        (Blocker::SetGone, EditorTask::OpenSet),
        (
            Blocker::SetUnreadable { path: settings.clone(), trouble: trouble.clone() },
            EditorTask::Open(settings, Some(7)),
        ),
        (Blocker::NoCards { tokens: 2, unreadable: 1 }, EditorTask::SetPage),
        (Blocker::NoPrintRuns, EditorTask::NewBoosters),
        (Blocker::FileGone { file: night.clone(), used_by: None }, EditorTask::NewBoosters),
        (Blocker::FileGone { file: sheet.clone(), used_by: Some(night.clone()) }, open_night.clone()),
        (
            Blocker::FileUnreadable { file: sheet.clone(), trouble: trouble.clone() },
            EditorTask::Open(sheet.path.clone(), Some(7)),
        ),
        (Blocker::OutOfDate(sheet.clone()), open_sheet.clone()),
        (Blocker::CardsGone { file: sheet.clone(), cards: cards.clone() }, open_sheet.clone()),
        (
            Blocker::CardsUnreadable { file: sheet.clone(), cards: cards.clone(), first: card.clone(), trouble },
            EditorTask::Open(card, Some(7)),
        ),
        (Blocker::CardsLinked { file: sheet.clone(), cards: cards.clone() }, EditorTask::SetPage),
        (Blocker::CardsShared { file: sheet, cards }, open_sheet),
        (Blocker::PackSize { file: night.clone(), size: 101 }, open_night.clone()),
        (run(0, None), EditorTask::SetPage),
        (run(5, None), open_night.clone()),
        (run(5, Some(24)), size.clone()),
        (few(0, None), EditorTask::SetPage),
        (few(5, None), open_night.clone()),
        (few(5, Some(24)), size.clone()),
        (out(None), open_night),
        (out(Some(24)), size),
        (Blocker::PileTooSmall { have: 40, packs }, EditorTask::NewBoosters),
        (Blocker::TooFewDifferent { have: 2 }, EditorTask::SetPage),
        (Blocker::Unknown, EditorTask::SetPage),
    ];
    for (reason, task) in reasons {
        play.told.borrow_mut().clear();
        play.window
            .update(&mut play.cx, |v, _, cx| {
                v.preview = None;
                v.blocked = Blocked { reasons: vec![reason.clone()], instead: vec![] };
                cx.notify();
            })
            .unwrap();
        play.draw();
        assert!(play.shown("start-blocked") && !play.shown("start"), "{reason:?}");
        play.click(("fix", 0usize));
        assert_eq!(play.asked(), Some(task), "{reason:?}");
    }
}

#[gpui_kit::test]
fn llm_bots_without_an_ai_say_why_and_lead_to_set_up(cx: &mut TestAppContext) {
    let set = sample_copy(&["draft-night"]);
    let mut play = open(Some(set.path()), &[set.path()], cx);
    play.setup(Format::Booster);
    assert!(play.starts(), "Non-LLM bots play without an AI");
    play.click("set-up-ai");
    assert_eq!(play.asked(), Some(EditorTask::SetUpAi));
}

/// What the system says of a failed save stays in the log.
#[gpui_kit::test]
fn a_draft_that_cannot_be_saved_says_what_to_do(cx: &mut TestAppContext) {
    let set = sample_copy(&["draft-night"]);
    let mut play = open(Some(set.path()), &[set.path()], cx);
    play.setup(Format::Sealed);
    fs::write(set.path().join("drafts"), "a file").unwrap();
    play.click("start");
    let error = play.read(|v| v.error.clone()).expect("an error");
    assert!(error.contains("“drafts” in the set is a link or a file"), "{error}");
    fs::remove_file(set.path().join("drafts")).unwrap();
    play.click("start");
    assert!(play.read(|v| v.current.is_some() && v.error.is_none()));

    let say = |kind| save_problem(&anyhow::Error::from(std::io::Error::from(kind)), set.path(), "drafts");
    assert!(say(std::io::ErrorKind::StorageFull).contains("disk is full"));
    assert!(say(std::io::ErrorKind::PermissionDenied).contains("locked or read-only"));
    assert!(say(std::io::ErrorKind::NotFound).contains("isn't there any more"));
    assert!(say(std::io::ErrorKind::TimedOut).contains("Check that the disk"));
}

#[test]
fn play_this_deck_says_what_is_left_to_do() {
    use crate::draft_view::play::unsaved;
    assert!(unsaved(23).contains("add 17 more cards"));
    assert!(unsaved(39).contains("add 1 more card "));
    assert_eq!(unsaved(40), "To play this deck, click Save build first.");
}
