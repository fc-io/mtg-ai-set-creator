//! Limited in a window, with real clicks and keys: the sets added to it and
//! nothing else in the tree, each with its own rows; adding, removing and
//! finding them; its tabs, and that they come back.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use card::draft::{self, Build, Draft, Source, store};
use card::play::{ACTIVE_GAMES, Candidate, Library};
use gpui_kit::{AppContext as _, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};

use super::super::pane_group::SplitDirection;
use super::super::{TabItem, Workspace, games::LimitedEvent};
use super::{AddLimitedSet, LimitedPage, OpenPickOrder, Spot};
use crate::draft_view::{Part, sample_copy};
use crate::workspace::constructed::tests::{click, draw};

mod files;
mod finder;
mod places;

/// Two sets a draft can be dealt from, Alpha and Beta, and a library that
/// knows both; neither is added yet.
pub(super) struct Stage {
    _dir: tempfile::TempDir,
    _sets: [tempfile::TempDir; 2],
    pub(super) alpha: PathBuf,
    beta: PathBuf,
    pub(super) library: Library,
}

impl Stage {
    pub(super) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let sets = [sample_copy(&["draft-night"]), sample_copy(&["draft-night"])];
        let [alpha, beta] = [(&sets[0], "Alpha", "ALP"), (&sets[1], "Beta", "BET")].map(|(folder, name, code)| {
            let root = card::platform::canonical_or_same(folder.path());
            let file = root.join("set.toml");
            let mut set: toml::Table = fs::read_to_string(&file).unwrap().parse().unwrap();
            set.insert("name".into(), name.into());
            set.insert("code".into(), code.into());
            fs::write(file, set.to_string()).unwrap();
            root
        });
        let library = Library::open(&dir.path().join("play")).unwrap();
        let candidate = |path: &Path, name: &str, code: &str| Candidate {
            path: path.to_path_buf(),
            name: name.into(),
            code: code.into(),
        };
        library.register(&[candidate(&alpha, "Alpha", "ALP"), candidate(&beta, "Beta", "BET")]).unwrap();
        // Every set was looked at for drafts and games already.
        fs::create_dir_all(library.root().join(super::DIR)).unwrap();
        fs::write(library.root().join(super::DIR).join(super::UNSEEN), "").unwrap();
        Stage { _dir: dir, _sets: sets, alpha, beta, library }
    }

    pub(super) fn add(&self, codes: &[&str]) {
        let mut sets = self.library.sets().0;
        for code in codes {
            assert!(sets.set_in_limited(code, true));
        }
        self.library.save_sets(&sets).unwrap();
    }

    fn added(&self) -> Vec<String> {
        self.library.sets().0.in_limited().map(|set| set.code.clone()).collect()
    }
}

/// A saved Booster draft with Non-LLM bots, just dealt; `builds` of your
/// decks once `picked` to the end.
pub(super) fn event(root: &Path, picked: bool, builds: usize) -> String {
    let deal = draft::supply::deal(root, "draft-night", true, Some(7), 15).unwrap();
    let mut d = Draft { id: store::new_id(), deal, local: true, model: "Local".into(), ..Draft::default() };
    while picked && !d.complete() {
        for seat in 0..draft::SEATS {
            let turn = d.turn(seat).unwrap();
            let id = turn.offered[0];
            let (who, why, plan) = match seat {
                0 => (Source::Human, "", ""),
                _ => (Source::Local, "Why.", "Plan."),
            };
            d.lock(seat, turn, id, who, why.into(), plan.into()).unwrap();
        }
    }
    for _ in 0..builds {
        let build = draft::deck::local_build(&d, 0);
        d.builds.push(Build { source: Source::Human, ..build });
    }
    store::save(root, &d).unwrap();
    d.id
}

fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::workspace::bind_keys(cx);
    });
}

pub(super) fn open<'a>(
    library: Option<&Library>,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    open_with(library, Arc::new(crate::agent::stub::StubBackend), cx)
}

/// [`open`], `backend` answering the agent's chats.
pub(super) fn open_with<'a>(
    library: Option<&Library>,
    backend: Arc<dyn crate::agent::AgentBackend>,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    init(cx);
    let library = library.cloned();
    let mut workspace = None;
    let window = cx.add_window(|window, cx| {
        let view = cx.new(|cx| Workspace::limited(library, &[], backend, window, cx));
        workspace = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1600.), gpui_kit::px(1000.)));
    cx.update(|window, _| window.activate_window());
    draw(cx);
    draw(cx);
    (workspace.unwrap(), cx)
}

/// The rows in the tree, indented, sets by their names and games' folders by
/// their labels.
pub(super) fn rows(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |ws, cx| {
        let (rows, _) = ws.project_rows(ws.filter_query(cx).as_ref());
        let named = rows.iter().map(|row| {
            let name = match ws.limited_spot(&row.path) {
                Some((set, Spot::Set)) => set.name.clone(),
                Some((set, Spot::Event(id))) => format!("event {}", ws.limited_event(&set.root, &id).unwrap().state),
                Some((_, Spot::Build(_, n))) => format!("build {n}"),
                Some((_, spot)) => format!("{spot:?}"),
                None => ws.game_row(&row.path, false).unwrap().0,
            };
            format!("{}{name}", "  ".repeat(row.depth))
        });
        named.collect()
    })
}

const IN_A_SET: [&str; 6] = ["  PickOrder", "  Analytics", "  Events", "  Active Games (0)", "  Lobby", "  Game Lobby"];

pub(super) fn page(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<LimitedPage> {
    view.read_with(cx, |ws, _| match ws.active_item() {
        Some(TabItem::Limited(page)) => page.clone(),
        _ => panic!("expected one of Limited's tabs"),
    })
}

pub(super) fn part(page: &Entity<LimitedPage>, cx: &mut VisualTestContext) -> Option<Part> {
    page.read_with(cx, |page, cx| page.view().and_then(|view| view.read(cx).pane_part()))
}

pub(super) fn row(path: &Path) -> String {
    format!("tree-row {}", path.file_name().unwrap().to_string_lossy())
}

pub(super) fn titles(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |ws, cx| {
        let titles = ws.all_items().map(|item| match item {
            TabItem::Limited(page) => page.read(cx).title().to_string(),
            TabItem::Games(view) => view.read(cx).tab_title(),
            _ => panic!("another kind of tab"),
        });
        titles.collect()
    })
}

/// Everything the workspace asked of its window, from now on.
fn asked(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Rc<RefCell<Vec<LimitedEvent>>> {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let told = asked.clone();
    cx.update(|_, cx| {
        cx.subscribe(view, move |_, event: &LimitedEvent, _| told.borrow_mut().push(event.clone())).detach()
    });
    asked
}

#[gpui_kit::test]
fn only_added_sets_show_each_with_its_own_rows(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["BET"]);
    let (view, cx) = open(Some(&stage.library), cx);
    // Alpha is known, and not here. A set is open at first.
    assert_eq!(rows(&view, cx), [&["Beta"][..], &IN_A_SET].concat());
    assert!(cx.debug_bounds("tree-no-sets").is_none());
    assert!(cx.debug_bounds("tree-archive").is_none(), "an archive is a set's own");
    stage.add(&["ALP"]);
    view.update_in(cx, |ws, window, cx| ws.limited_sets_changed(window, cx));
    draw(cx);
    // Folded, as it wasn't there.
    assert_eq!(rows(&view, cx), [&["Alpha", "Beta"][..], &IN_A_SET].concat());
    click(cx, row(&stage.alpha));
    assert_eq!(rows(&view, cx), [&["Alpha"][..], &IN_A_SET, &["Beta"], &IN_A_SET].concat());
}

#[gpui_kit::test]
fn a_sets_events_are_listed_with_their_builds_and_those_closed_apart(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP", "BET"]);
    let ready = event(&stage.alpha, true, 2);
    let begun = event(&stage.alpha, false, 0);
    let away = event(&stage.alpha, false, 0);
    let (view, cx) = open(Some(&stage.library), cx);
    fs::write(stage.alpha.join("drafts/9-broken.json"), "{ not a draft").unwrap();
    crate::draft_view::EventSummary::read(&stage.alpha, &away).unwrap();
    view.update_in(cx, |ws, window, cx| {
        ws.close_limited_event(&stage.alpha, &away, window, cx).unwrap();
        ws.limited_activated(window, cx);
        ws.toggle_expanded(Spot::Events.path(&stage.alpha), cx);
        ws.toggle_expanded(stage.beta.clone(), cx);
    });
    draw(cx);
    let all = rows(&view, cx);
    let events: Vec<&str> = all.iter().map(String::as_str).skip(3).take(6).collect();
    // Newest first; the one that doesn't read is named, and hides nothing.
    let expected = ["  Events", "    event ", "    event 0/45", "    event done", "  Closed", "  Active Games (0)"];
    assert_eq!(events, expected);
    let summary = |id: &str, cx: &mut VisualTestContext| {
        view.read_with(cx, |ws, _| ws.limited_event(&stage.alpha, id).unwrap().clone())
    };
    assert!(summary("9-broken", cx).problem.unwrap().contains("9-broken.json"));
    assert!(summary(&away, cx).closed && !summary(&begun, cx).closed);
    // The arrow folds an event's builds out; the row itself opens it.
    click(cx, "limited-fold".into());
    assert!(rows(&view, cx).contains(&"      build 2".to_owned()));
    assert_eq!(view.read_with(cx, |ws, _| ws.all_items().count()), 0);
    click(cx, "tree-row build-1".into());
    let path = Spot::Event(ready).path(&stage.alpha);
    assert_eq!(page(&view, cx).read_with(cx, |page, _| page.path().to_owned()), path);
    // Reopened, it is back among the events, and nothing is left closed.
    view.update(cx, |ws, cx| ws.reopen_event(&stage.alpha, &away, cx).unwrap());
    draw(cx);
    assert!(!rows(&view, cx).contains(&"  Closed".to_owned()));
}

#[gpui_kit::test]
fn a_set_is_added_and_removed_and_only_the_librarys_list_changes(cx: &mut TestAppContext) {
    let stage = Stage::new();
    let before = tree_of(&stage.beta);
    let (view, cx) = open(Some(&stage.library), cx);
    let events = asked(&view, cx);
    assert!(cx.debug_bounds("tree-no-sets").is_some());
    click(cx, "tree-add-set".into());
    let choices = view.read_with(cx, |ws, cx| ws.palette.as_ref().unwrap().view.read(cx).shown());
    assert_eq!(choices, ["Alpha", "Beta", "Choose a Set Folder…"]);
    cx.simulate_input("beta");
    cx.simulate_keystrokes("enter");
    draw(cx);
    assert_eq!(stage.added(), ["BET"]);
    assert!(events.borrow().contains(&LimitedEvent::Library), "to commit");
    assert_eq!(rows(&view, cx), [&["Beta"][..], &IN_A_SET].concat());
    // It opens on its Draft Lobby, with that set.
    assert_eq!(titles(&view, cx), ["BET · Draft Lobby"]);
    let lobby = page(&view, cx);
    assert_eq!(part(&lobby, cx), Some(Part::Lobby));
    assert_eq!(lobby.read_with(cx, |page, _| page.root().to_path_buf()), stage.beta);
    // Not offered again.
    cx.dispatch_action(AddLimitedSet);
    draw(cx);
    let choices = view.read_with(cx, |ws, cx| ws.palette.as_ref().unwrap().view.read(cx).shown());
    assert_eq!(choices, ["Alpha", "Choose a Set Folder…"]);
    cx.simulate_keystrokes("escape");
    draw(cx);
    // Removed with the mouse: its tab goes too.
    let at = cx.debug_bounds(Box::leak(row(&stage.beta).into_boxed_str())).unwrap().center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    draw(cx);
    cx.simulate_keystrokes("up enter");
    draw(cx);
    assert!(stage.added().is_empty());
    assert!(rows(&view, cx).is_empty());
    assert_eq!(view.read_with(cx, |ws, _| ws.all_items().count()), 0);
    assert_eq!(tree_of(&stage.beta), before, "nothing in the set changed");
    assert_eq!(stage.library.sets().0.list().len(), 2, "Play Mode still knows it");
}

/// Every file of a set but the caches under `.mtg/`.
fn tree_of(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path()) {
            match entry.is_dir() {
                true if entry.ends_with(".mtg") => {}
                true => dirs.push(entry),
                false => files.push((entry.clone(), fs::read(entry).unwrap())),
            }
        }
    }
    files.sort();
    files
}

#[gpui_kit::test]
fn a_folder_that_is_no_set_is_refused(cx: &mut TestAppContext) {
    let stage = Stage::new();
    let (view, cx) = open(Some(&stage.library), cx);
    let folder = stage._dir.path().to_path_buf();
    view.update_in(cx, |ws, window, cx| ws.add_set_chosen(Some(folder), window, cx));
    let notice = view.read_with(cx, |ws, _| ws.notice.clone().unwrap());
    assert!(notice.contains("isn't a set's folder"), "{notice}");
    assert!(stage.added().is_empty());
}

#[gpui_kit::test]
fn the_search_finds_sets_events_and_pages(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP", "BET"]);
    event(&stage.alpha, true, 1);
    let (view, cx) = open(Some(&stage.library), cx);
    // Both folded: a search reads what it looks through.
    view.update(cx, |ws, cx| {
        ws.toggle_expanded(stage.alpha.clone(), cx);
        ws.toggle_expanded(stage.beta.clone(), cx);
    });
    draw(cx);
    let find = |text: &str, cx: &mut VisualTestContext| {
        view.update_in(cx, |ws, window, cx| {
            ws.filter.update(cx, |filter, cx| filter.set_value(text.to_owned(), window, cx));
            ws.search_changed(cx);
        });
        draw(cx);
        draw(cx);
        rows(&view, cx)
    };
    // By the set's name or code: all of it.
    assert_eq!(find("beta", cx), [&["Beta"][..], &IN_A_SET].concat());
    assert_eq!(find("bet", cx).first().unwrap(), "Beta");
    // An event by its format and by its booster, with the set it is in.
    assert_eq!(find("draft night", cx), ["Alpha", "  Events", "    event done", "      build 1"]);
    // A page, in every set.
    assert_eq!(find("pick order", cx), ["Alpha", "  PickOrder", "Beta", "  PickOrder"]);
    assert_eq!(find("game lobby", cx), ["Alpha", "  Game Lobby", "Beta", "  Game Lobby"]);
    assert!(find("nothing like it", cx).is_empty());
}

#[gpui_kit::test]
fn each_row_opens_its_tab_and_again_shows_it(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP", "BET"]);
    let id = event(&stage.beta, false, 0);
    let (view, cx) = open(Some(&stage.library), cx);
    view.update(cx, |ws, cx| {
        ws.toggle_expanded(stage.alpha.clone(), cx);
        ws.toggle_expanded(Spot::Events.path(&stage.beta), cx);
    });
    draw(cx);
    let opens = [
        (Spot::PickOrder, Part::PickOrder, "BET · Pick order".to_owned()),
        (Spot::Analytics, Part::Analytics, "BET · Set analytics".to_owned()),
        (Spot::Lobby, Part::Lobby, "BET · Draft Lobby".to_owned()),
        (Spot::Event(id.clone()), Part::Table, crate::draft_view::EventSummary::read(&stage.beta, &id).unwrap().title),
    ];
    for (n, (spot, shows, title)) in opens.iter().enumerate() {
        let path = spot.path(&stage.beta);
        click(cx, row(&path));
        assert_eq!(titles(&view, cx).len(), n + 1);
        let page = page(&view, cx);
        assert_eq!(part(&page, cx), Some(*shows));
        assert_eq!(&page.read_with(cx, |page, _| page.title().to_string()), title);
        assert_eq!(view.read_with(cx, |ws, cx| ws.active_tree_path(cx)), Some(path));
        assert_eq!(view.read_with(cx, |ws, cx| ws.active_limited_set(cx).unwrap().code.clone()), "BET");
    }
    // Its games are step 3's tabs, of the same set.
    let lobby = stage.beta.join(".mtg/Games");
    click(cx, row(&lobby));
    assert_eq!(titles(&view, cx).last().unwrap(), "BET · Game Lobby");
    // Again: the tabs there are, not more.
    for (spot, ..) in &opens {
        click(cx, row(&spot.path(&stage.beta)));
    }
    assert_eq!(titles(&view, cx).len(), opens.len() + 1);
    // The menu's Pick Order is the active tab's set's, though Alpha is there.
    cx.dispatch_action(OpenPickOrder);
    draw(cx);
    assert_eq!(page(&view, cx).read_with(cx, |page, _| page.title().to_string()), "BET · Pick order");
}

#[gpui_kit::test]
fn the_arrows_only_move_and_enter_opens(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP"]);
    let (view, cx) = open(Some(&stage.library), cx);
    click(cx, row(&stage.alpha));
    click(cx, row(&stage.alpha));
    cx.simulate_keystrokes("down down down down down");
    draw(cx);
    assert_eq!(view.read_with(cx, |ws, _| ws.all_items().count()), 0, "no packs dealt on the way");
    assert_eq!(view.read_with(cx, |ws, _| ws.tree_selected.clone()), Some(Spot::Lobby.path(&stage.alpha)));
    cx.simulate_keystrokes("enter");
    draw(cx);
    assert_eq!(titles(&view, cx), ["ALP · Draft Lobby"]);
}

/// Start in a lobby's tab: the tab is the event's, its row is there, and the
/// window is told what to commit.
#[gpui_kit::test]
fn a_lobbys_tab_becomes_the_event_it_starts(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP"]);
    let (view, cx) = open(Some(&stage.library), cx);
    click(cx, row(&Spot::Lobby.path(&stage.alpha)));
    let events = asked(&view, cx);
    let tab = page(&view, cx);
    let draft = tab.read_with(cx, |page, _| page.view().unwrap().clone());
    draft.update(cx, |view, cx| view.start_now(cx));
    draw(cx);
    let id = store::load(&stage.alpha).unwrap().remove(0).id;
    assert_eq!(tab.read_with(cx, |page, _| page.path().to_owned()), Spot::Event(id.clone()).path(&stage.alpha));
    assert!(titles(&view, cx)[0].starts_with("Draft · "));
    assert_eq!(part(&tab, cx), Some(Part::Table));
    assert!(view.read_with(cx, |ws, _| ws.limited_event(&stage.alpha, &id).is_some()));
    let changed = LimitedEvent::Changed(stage.alpha.clone(), format!("drafts/{id}.json"));
    assert!(events.borrow().contains(&changed));
    // A new lobby that goes on with it shows the tab it has.
    view.update_in(cx, |ws, window, cx| ws.open_path(Spot::Lobby.path(&stage.alpha), window, cx));
    draw(cx);
    let lobby = page(&view, cx);
    assert_ne!(lobby, tab);
    let draft = lobby.read_with(cx, |page, _| page.view().unwrap().clone());
    draft.update(cx, |view, cx| view.go_on_with_event(&id, cx));
    draw(cx);
    assert_eq!(page(&view, cx), tab);
    assert_eq!(part(&lobby, cx), Some(Part::Lobby));
    assert_eq!(titles(&view, cx).len(), 2);
}

#[gpui_kit::test]
fn a_split_shares_the_event_and_closing_it_closes_both(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP"]);
    let id = event(&stage.alpha, false, 0);
    let (view, cx) = open(Some(&stage.library), cx);
    view.update_in(cx, |ws, window, cx| {
        ws.open_path(Spot::Event(id.clone()).path(&stage.alpha), window, cx);
        ws.split(SplitDirection::Right, window, cx);
    });
    draw(cx);
    assert_eq!(view.read_with(cx, |ws, _| (ws.panes.len(), ws.limited_pages().len())), (2, 2));
    view.update_in(cx, |ws, window, cx| ws.close_limited_event(&stage.alpha, &id, window, cx).unwrap());
    draw(cx);
    assert_eq!(view.read_with(cx, |ws, _| ws.all_items().count()), 0);
    assert!(store::read(&stage.alpha, &id).unwrap().closed);
    // Opened all the same, it says so and is reopened there.
    view.update_in(cx, |ws, window, cx| ws.open_path(Spot::Event(id.clone()).path(&stage.alpha), window, cx));
    draw(cx);
    let tab = page(&view, cx);
    assert_eq!(tab.read_with(cx, |page, _| page.why().map(str::to_owned)).unwrap(), "This event is closed.");
    tab.update(cx, |_, cx| cx.emit(super::page::Offer::Reopen));
    draw(cx);
    assert_eq!(part(&tab, cx), Some(Part::Table));
    assert!(!store::read(&stage.alpha, &id).unwrap().closed);
}

#[gpui_kit::test]
fn tabs_splits_and_folders_come_back_after_a_restart(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP", "BET"]);
    let id = event(&stage.alpha, false, 0);
    let gone = event(&stage.beta, false, 0);
    {
        let (view, cx) = open(Some(&stage.library), cx);
        view.update_in(cx, |ws, window, cx| {
            ws.open_path(Spot::PickOrder.path(&stage.alpha), window, cx);
            ws.open_path(Spot::Event(gone.clone()).path(&stage.beta), window, cx);
            ws.open_path(Spot::Event(id.clone()).path(&stage.alpha), window, cx);
            ws.split(SplitDirection::Right, window, cx);
            ws.open_path(Spot::Lobby.path(&stage.beta), window, cx);
            ws.toggle_expanded(stage.beta.clone(), cx);
        });
        draw(cx);
        assert_eq!(titles(&view, cx).len(), 5);
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
    }
    // The session is the library's, not a set's.
    let session = stage.library.root().join(".mtg/limited/.mtg/session.toml");
    assert!(session.is_file());
    // One event was deleted meanwhile: its tab stays away.
    fs::remove_file(Spot::Event(gone).path(&stage.beta)).unwrap();
    let (view, cx) = open(Some(&stage.library), cx);
    let titles = titles(&view, cx);
    assert_eq!(titles.len(), 4, "{titles:?}");
    assert_eq!((titles[0].as_str(), titles[3].as_str()), ("ALP · Pick order", "BET · Draft Lobby"));
    view.read_with(cx, |ws, _| {
        assert_eq!(ws.panes.len(), 2);
        assert_eq!(ws.active_item().map(|item| matches!(item, TabItem::Limited(_))), Some(true));
        assert!(ws.expanded.contains(&stage.alpha));
    });
    assert_eq!(part(&page(&view, cx), cx), Some(Part::Lobby));
}

#[gpui_kit::test]
fn a_missing_set_says_so_keeps_its_tabs_and_comes_back(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP", "BET"]);
    let id = event(&stage.beta, false, 0);
    {
        let (view, cx) = open(Some(&stage.library), cx);
        view.update_in(cx, |ws, window, cx| {
            ws.open_path(Spot::Lobby.path(&stage.beta), window, cx);
            ws.open_path(Spot::Event(id.clone()).path(&stage.beta), window, cx);
        });
        draw(cx);
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
    }
    let away = stage._dir.path().join("away");
    fs::rename(&stage.beta, &away).unwrap();
    let (view, cx) = open(Some(&stage.library), cx);
    // A row of its own, with nothing under it; Alpha is as it was.
    assert_eq!(rows(&view, cx), [&["Alpha"][..], &IN_A_SET, &["Beta"]].concat());
    assert_eq!(titles(&view, cx).len(), 2);
    let tab = page(&view, cx);
    let why = tab.read_with(cx, |page, _| page.why().unwrap().to_owned());
    assert!(why.contains("isn't at") && why.contains("Nothing is lost"), "{why}");
    assert!(cx.debug_bounds("limited-note").is_some());
    assert_eq!(stage.added(), ["ALP", "BET"], "it stays in the list");
    fs::rename(&away, &stage.beta).unwrap();
    view.update_in(cx, |ws, window, cx| ws.limited_activated(window, cx));
    draw(cx);
    assert_eq!(part(&tab, cx), Some(Part::Table));
    assert_eq!(rows(&view, cx).iter().filter(|row| *row == "  Lobby").count(), 2);
}

#[gpui_kit::test]
fn without_a_library_it_works_and_says_nothing_is_remembered(cx: &mut TestAppContext) {
    let stage = Stage::new();
    let (view, cx) = open(None, cx);
    let says = |cx: &mut VisualTestContext| {
        cx.update(|window, _| gpui_kit::test::TestWindowExt::try_find(window, "no-play-library").is_some())
    };
    assert!(says(cx));
    view.update_in(cx, |ws, window, cx| ws.add_limited_set(&stage.alpha, window, cx).unwrap());
    draw(cx);
    assert_eq!(rows(&view, cx), [&["Alpha"][..], &IN_A_SET].concat());
    assert_eq!(part(&page(&view, cx), cx), Some(Part::Lobby));
    view.update_in(cx, |ws, window, cx| ws.remove_limited_set(&stage.alpha, window, cx).unwrap());
    draw(cx);
    assert!(rows(&view, cx).is_empty());
    assert!(says(cx), "still, whatever else the status bar said");
    assert_eq!(stage.added(), [""; 0]);
}

/// Picks made in one tab reach the set's other tabs, when they show.
#[gpui_kit::test]
fn a_sets_other_tabs_follow_its_events(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP"]);
    let (view, cx) = open(Some(&stage.library), cx);
    view.update_in(cx, |ws, window, cx| ws.open_path(Spot::Lobby.path(&stage.alpha), window, cx));
    draw(cx);
    let lobby = page(&view, cx);
    let count =
        |cx: &mut VisualTestContext| lobby.read_with(cx, |page, cx| page.view().unwrap().read(cx).events_listed());
    assert_eq!(count(cx), 0);
    view.update_in(cx, |ws, window, cx| ws.open_path(Spot::PickOrder.path(&stage.alpha), window, cx));
    let id = event(&stage.alpha, false, 0);
    let file = Spot::Event(id).path(&stage.alpha);
    view.update(cx, |ws, cx| ws.limited_files_changed(&stage.alpha, &[file].into(), cx));
    draw(cx);
    assert_eq!(count(cx), 0, "behind another tab it waits");
    view.update_in(cx, |ws, window, cx| ws.open_path(Spot::Lobby.path(&stage.alpha), window, cx));
    draw(cx);
    assert_eq!(count(cx), 1);
    assert!(rows(&view, cx).contains(&"  Active Games (0)".to_owned()));
    assert!(!stage.alpha.join(ACTIVE_GAMES).exists(), "nothing new is written in the set");
}
