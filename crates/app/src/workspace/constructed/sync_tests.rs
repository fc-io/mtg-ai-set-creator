//! Collections shared on GitHub in Constructed's window: the set's own flow on
//! the collection of the active tab, through local bare repositories standing
//! in for GitHub. (The engine under it: `sync/src/collection_tests.rs`.)

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use card::play::{DeckOp, Library, PlayChange, deck_rel};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::super::sync_run::tests::{Other, bare, git, id};
use super::super::{TabItem, Workspace};
use super::tests::{draw, library, window};
use crate::github::dialog::{GithubDialog, Mode, Opened, SetInfo, fetch_collection};

/// Signed in as Fredrik, as far as this computer knows.
pub(super) fn sign_in(cx: &mut VisualTestContext) {
    let user = sync::github::User { login: "fredrik".into(), id: 7, name: Some("Fredrik".into()) };
    cx.update(|_, cx| crate::github::account::signed_in(user, cx));
}

/// Shares the collection in `folder` by the dialog's own way, once its
/// repository is made; its address.
pub(super) fn share(view: &Entity<Workspace>, folder: &str, dir: &Path, cx: &mut VisualTestContext) -> String {
    let there = dir.join(format!("{folder}-github"));
    std::fs::create_dir_all(&there).unwrap();
    let url = bare(&there);
    let to = url.clone();
    view.update_in(cx, |this, window, cx| {
        let root = this.library().unwrap().collection_dir(folder);
        this.github_dialog_on(Mode::Share, Some(&root), window, cx);
        let dialog = this.sync.dialog.clone().unwrap();
        this.share_to(to, dialog, cx);
    });
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        this.sync.dialog = None;
        cx.notify();
    });
    draw(cx);
    url
}

/// The words of the status bar for the active collection, and of another's trouble.
fn status(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> (Option<(String, String)>, Option<String>) {
    view.read_with(cx, |this, cx| {
        let own = this.sync_root(cx).map(|root| {
            let (label, _, tip) = this.sync_status_words(&root, cx);
            (label, tip)
        });
        (own, this.other_trouble(cx).map(|(_, label, ..)| label))
    })
}

fn notice(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |this, _| this.notice.clone().map(|notice| notice.to_string()).unwrap_or_default())
}

pub(super) fn sync_now(view: &Entity<Workspace>, folder: &str, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| {
        let root = this.library().unwrap().collection_dir(folder);
        this.sync_now(&root, cx);
    });
    cx.run_until_parked();
    draw(cx);
}

/// The library with the collections Nordic (a deck, Burn) and Home (a deck,
/// Elves), in a window.
fn two_collections(cx: &mut TestAppContext) -> (tempfile::TempDir, Library, Entity<Workspace>, &mut VisualTestContext) {
    let (dir, library) = library();
    library.new_collection(&["ALP".into()], Some("Nordic")).unwrap();
    library.new_collection(&["ALP".into()], Some("Home")).unwrap();
    for (folder, name) in [("Nordic", "Burn"), ("Home", "Elves")] {
        let key = library.new_deck(folder, name).unwrap();
        let mut deck = library.deck(&key).unwrap();
        deck.main = vec!["4 ALP:bolt".into()];
        library.save_deck_and_commit(&key, &deck).unwrap();
    }
    let (view, cx) = window(cx, &library);
    sign_in(cx);
    let library = view.read_with(cx, |this, _| this.library().unwrap().clone());
    (dir, library, view, cx)
}

fn open_deck(view: &Entity<Workspace>, key: &str, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| this.open_deck(key, window, cx));
    draw(cx);
}

#[gpui_kit::test]
fn a_collection_is_shared_and_syncs_as_a_set_does(cx: &mut TestAppContext) {
    let (dir, library, view, cx) = two_collections(cx);
    assert_eq!(status(&view, cx).0, None, "no collection's tab is active");
    open_deck(&view, "Nordic/Burn", cx);
    let share_tip = "Share this collection on GitHub to work on it with others";
    assert_eq!(status(&view, cx).0, Some(("☁ Share".into(), share_tip.into())));
    assert!(cx.update(|window, _| window.try_find("sync-status")).is_some(), "in the status bar");

    let url = share(&view, "Nordic", dir.path(), cx);
    assert!(library.is_shared("Nordic") && !library.is_shared("Home"));
    assert_eq!(status(&view, cx).0.unwrap().0, "✓ Synced just now");
    assert_eq!(notice(&view, cx), "Synced Nordic with GitHub");
    assert!(view.read_with(cx, |this, cx| this.menu_state(cx).shared()));
    let there = git(dir.path(), &["--git-dir", &url, "log", "--format=%an|%s", "main"]);
    assert!(there.contains("|Save deck Burn") && there.contains("Fredrik|"), "{there}");
    let named = git(dir.path(), &["--git-dir", &url, "show", "main:format.toml"]);
    assert!(named.contains("ALP = \"Alpha\""), "its sets by name: {named}");

    // The other one is as it was.
    open_deck(&view, "Home/Elves", cx);
    assert_eq!(status(&view, cx).0.unwrap().0, "☁ Share");
    assert!(!view.read_with(cx, |this, cx| this.menu_state(cx).shared()));

    // An edit goes up by itself, in the library's own words.
    let mut burn = library.deck("Nordic/Burn").unwrap();
    burn.notes = "Go face.".into();
    library.save_deck("Nordic/Burn", &burn).unwrap();
    let paths = std::collections::HashSet::from([library.root().join(deck_rel("Nordic/Burn"))]);
    view.update_in(cx, |this, window, cx| this.library_changed(&paths, window, cx));
    cx.executor().advance_clock(std::time::Duration::from_secs(121));
    cx.run_until_parked();
    assert_eq!(git(dir.path(), &["--git-dir", &url, "log", "-1", "--format=%s", "main"]).trim(), "Save deck Burn");

    // Hers comes in, and the sidebar has it.
    let anna = Other::new(&url, dir.path().join("anna"));
    anna.write("decks/Trolls.toml", "name = \"Trolls\"\nmain = [\"4 ALP:bear\"]\n");
    anna.sync();
    sync_now(&view, "Nordic", cx);
    assert_eq!(notice(&view, cx), "Synced Nordic: decks/Trolls.toml came in from GitHub");
    assert_eq!(view.read_with(cx, |this, _| this.deck_name("Nordic/Trolls")), "Trolls");

    // History lists what everyone did.
    open_deck(&view, "Nordic/Burn", cx);
    let count = view.read_with(cx, |this, cx| this.active_card_tab().unwrap().read(cx).history_state().count);
    assert_eq!(count, Some(3), "made, saved, its notes");
}

#[gpui_kit::test]
fn a_problem_in_another_collection_shows_and_leads_to_it(cx: &mut TestAppContext) {
    let (dir, library, view, cx) = two_collections(cx);
    let url = share(&view, "Nordic", dir.path(), cx);
    let anna = Other::new(&url, dir.path().join("anna"));
    anna.write("decks/Burn.toml", "name = \"Burn\"\nmain = [\"4 ALP:bolt\", \"4 ALP:bear\"]\n");
    anna.sync();
    let mut burn = library.deck("Nordic/Burn").unwrap();
    burn.main = vec!["4 ALP:bolt".into(), "2 BET:owl".into()];
    library.save_deck("Nordic/Burn", &burn).unwrap();
    open_deck(&view, "Home/Elves", cx);
    sync_now(&view, "Nordic", cx);
    assert!(notice(&view, cx).starts_with("Nordic: 1 file changed on both sides"), "{}", notice(&view, cx));
    let resolving = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        view.read_with(cx, |this, cx| match this.active_item() {
            Some(TabItem::Resolve(view)) => Some(view.read(cx).root().to_path_buf()),
            _ => None,
        })
    };
    let nordic = library.collection_dir("Nordic");
    assert_eq!(resolving(&view, cx), Some(nordic.clone()), "its page opened by itself");

    // Later, on the other collection's deck: said beside its own.
    open_deck(&view, "Home/Elves", cx);
    let (own, other) = status(&view, cx);
    assert_eq!(own.unwrap().0, "☁ Share");
    assert!(other.unwrap().starts_with("⚠ Nordic: 1 conflict waiting"));
    cx.update(|window, cx| window.click("sync-status-other", cx));
    draw(cx);
    assert_eq!(resolving(&view, cx), Some(nordic.clone()));
    // The page is the collection's: its menus and status are.
    assert!(status(&view, cx).0.unwrap().0.starts_with("⚠ 1 conflict waiting"));
    assert_eq!(status(&view, cx).1, None);
    assert!(view.read_with(cx, |this, cx| this.menu_state(cx).conflicts));

    // Restore and Undo leave the file that waits alone, and say why.
    let path = library.root().join(deck_rel("Nordic/Burn"));
    let first = git(&nordic, &["log", "--format=%H", "--reverse", "--", "decks/Burn.toml"]);
    let first = first.lines().next().unwrap().to_owned();
    view.update_in(cx, |this, window, cx| this.restore_version(&path, &first, window, cx));
    cx.run_until_parked();
    assert!(
        notice(&view, cx).contains("a sync conflict holds collections/Nordic/decks/Burn.toml back"),
        "{}",
        notice(&view, cx)
    );
    assert_eq!(library.deck("Nordic/Burn").unwrap().main, burn.main);

    // Force Sync settles it.
    view.update(cx, |this, cx| this.open_force_sync(&nordic, cx));
    draw(cx);
    view.update_in(cx, |this, window, cx| this.run_force_sync(sync::merge::Side::Theirs, window, cx));
    cx.run_until_parked();
    draw(cx);
    assert_eq!(library.deck("Nordic/Burn").unwrap().main, ["4 ALP:bolt", "4 ALP:bear"]);
    assert_eq!(resolving(&view, cx), None, "the page is done");
    open_deck(&view, "Home/Elves", cx);
    assert_eq!(status(&view, cx).1, None);
}

#[gpui_kit::test]
fn a_shared_collection_is_renamed_unshared_and_deleted(cx: &mut TestAppContext) {
    let (dir, library, view, cx) = two_collections(cx);
    let url = share(&view, "Nordic", dir.path(), cx);
    open_deck(&view, "Nordic/Burn", cx);
    // Renamed while a sync works in its folder: the folder follows after.
    let syncing = card::play::Busy::new(&library.collection_dir("Nordic"));
    view.update_in(cx, |this, window, cx| this.rename_collection("Nordic", "Northern", window, cx)).unwrap();
    assert!(library.collection_dir("Nordic").is_dir());
    drop(syncing);
    sync_now(&view, "Nordic", cx);
    assert!(!library.collection_dir("Nordic").exists() && library.is_shared("Northern"));
    let active = view.read_with(cx, |this, cx| this.active_path(cx).unwrap());
    assert_eq!(active, library.root().join(deck_rel("Northern/Burn")), "the open deck went along");
    assert_eq!(status(&view, cx).0.unwrap().0, "✓ Synced just now");
    assert!(git(dir.path(), &["--git-dir", &url, "show", "main:collection.toml"]).contains("Northern"));

    // Stop Sharing…, from the dialog.
    let root = library.collection_dir("Northern");
    view.update_in(cx, |this, window, cx| this.github_dialog_on(Mode::StopSharing, Some(&root), window, cx));
    draw(cx);
    cx.update(|window, cx| window.click("github-stop-sharing", cx));
    cx.run_until_parked();
    assert!(!library.is_shared("Northern"));
    assert_eq!(notice(&view, cx), "Northern is no longer shared from this computer");
    assert_eq!(status(&view, cx).0.unwrap().0, "☁ Share");
    let before = git(dir.path(), &["--git-dir", &url, "rev-parse", "main"]);

    // Shared again (another repository), then deleted here alone.
    share(&view, "Northern", dir.path(), cx);
    view.update_in(cx, |this, window, cx| this.delete_collection("Northern", window, cx)).unwrap();
    cx.run_until_parked();
    assert_eq!(git(dir.path(), &["--git-dir", &url, "rev-parse", "main"]), before);
    assert!(view.read_with(cx, |this, cx| this.sync_roots(cx).len()) == 1);
}

/// What `fetch_collection` made of the repository at `url`.
fn fetch(url: &str, library: &Library) -> anyhow::Result<Opened> {
    let mut progress = |_| {};
    fetch_collection(url, "ann/nordic", library.root(), None, &id("Fredrik"), &mut progress, &AtomicBool::new(false))
}

#[gpui_kit::test]
fn a_collection_from_github_goes_into_the_play_library(cx: &mut TestAppContext) {
    let (dir, library, view, cx) = two_collections(cx);
    let url = share(&view, "Nordic", dir.path(), cx);
    // Someone else, with a collection of the same name and none of its sets.
    let other = Library::open(&dir.path().join("other/play")).unwrap();
    other.new_collection(&[], Some("Nordic")).unwrap();
    other.new_deck("Nordic", "Mine").unwrap();
    assert_eq!(fetch(&url, &other).unwrap(), Opened::Collection("Nordic 2".into()));
    assert!(other.deck("Nordic/Mine").is_ok() && other.deck("Nordic 2/Burn").is_ok());
    assert!(other.is_shared("Nordic 2") && !other.is_shared("Nordic"));
    assert!(std::fs::read_dir(other.root().join(".mtg/incoming")).unwrap().next().is_none(), "nothing left behind");
    // Asked for again: the one there, synced.
    library.new_deck("Nordic", "Later").unwrap();
    sync_now(&view, "Nordic", cx);
    assert_eq!(fetch(&url, &other).unwrap(), Opened::Collection("Nordic 2".into()));
    assert!(other.deck("Nordic 2/Later").is_ok());

    // A repository of a set, or of nothing the app knows: said, nothing kept.
    let there = dir.path().join("a-set");
    std::fs::create_dir_all(&there).unwrap();
    let set_url = bare(&there);
    let work = there.join("work");
    git(&there, &["clone", "-q", &set_url, &work.to_string_lossy()]);
    std::fs::write(work.join("set.toml"), "name = \"S\"\n").unwrap();
    git(&work, &["add", "."]);
    git(&work, &["-c", "user.name=A", "-c", "user.email=a@x", "commit", "-qm", "Set"]);
    git(&work, &["push", "-q", "origin", "HEAD:main"]);
    let err = fetch(&set_url, &other).unwrap_err().to_string();
    assert_eq!(err, "ann/nordic holds a set, not a deck collection: open it in an editor window.");
    assert_eq!(other.collections().0.list.len(), 2);
    assert!(std::fs::read_dir(other.root().join(".mtg/incoming")).unwrap().next().is_none());

    // In its window it opens on its cards, and syncs from then on.
    assert_eq!(fetch(&url, &library).unwrap(), Opened::Collection("Nordic".into()), "his own: it is here");
    view.update_in(cx, |this, window, cx| this.collection_arrived("Nordic", window, cx));
    draw(cx);
    assert!(view.read_with(cx, |this, _| matches!(this.active_item(), Some(TabItem::FormatCards(_)))));
    assert_eq!(notice(&view, cx), "Nordic is in Constructed, and syncs with GitHub from here on");
}

#[gpui_kit::test]
fn a_deck_of_a_set_that_isnt_here_opens_and_stays_as_it_is(cx: &mut TestAppContext) {
    let (dir, library, view, cx) = two_collections(cx);
    let url = share(&view, "Nordic", dir.path(), cx);
    let anna = Other::new(&url, dir.path().join("anna"));
    let text = "# hers\nname = \"Far\"\nmain = [\"4 ALP:bolt\", \"3 FAR:wolf\", \"1 FAR:ice/bear\"]\ninterest = [\"FAR:owl\"]\n";
    anna.write("decks/Far.toml", text);
    let collection = std::fs::read_to_string(anna.root.join("format.toml")).unwrap();
    let collection = collection
        .replace("sets = [\"ALP\"]", "sets = [\"ALP\", \"FAR\"]")
        .replace("[set_names]", "[set_names]\nFAR = \"Far Lands\"");
    assert!(collection.contains("Far Lands") && collection.contains("\"FAR\"]"), "{collection}");
    anna.write("format.toml", &collection);
    anna.sync();
    sync_now(&view, "Nordic", cx);
    open_deck(&view, "Nordic/Far", cx);
    let deck = view.read_with(cx, |this, _| this.open_deck_view("Nordic/Far").unwrap());
    let said = deck.read_with(cx, |deck, _| deck.missing_sets());
    assert_eq!(said, ["Far Lands (FAR)"]);
    assert!(cx.debug_bounds("deck-missing-sets").is_some(), "over its sections");
    let hints = deck.read_with(cx, |deck, _| deck.facts().unwrap().hints);
    assert_eq!(
        hints[0],
        "The set Far Lands (FAR) isn't on this computer. Its cards stay in the deck, but the deck can't be played until you have the set."
    );
    // Opened, looked at, synced: not a byte changed.
    view.update(cx, |this, cx| this.write_all(cx));
    sync_now(&view, "Nordic", cx);
    let path = library.root().join(deck_rel("Nordic/Far"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    // Edited in the preview, and by the agent: its other lines stay.
    view.update(cx, |this, cx| {
        let bear = card::decks::Slot::Card("ALP:bear".into());
        this.add_to_deck("Nordic/Far", &[(card::decks::Part::Main, bear)], cx)
    })
    .unwrap();
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    let op = DeckOp::Remove { part: card::decks::Part::Main, card: "ALP:bolt".into(), count: Some(1) };
    library.apply(&[PlayChange::EditDeck { key: "Nordic/Far".into(), rename: None, ops: vec![op] }]).unwrap();
    let mut main = library.deck("Nordic/Far").unwrap().main;
    main.sort();
    assert_eq!(main, ["1 ALP:bear", "1 FAR:ice/bear", "3 ALP:bolt", "3 FAR:wolf"]);
}

#[gpui_kit::test]
fn a_collections_folder_isnt_opened_as_a_set(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    let (editor, cx, _set) = super::super::tests::workspace(&["Bear"], cx);
    let before = editor.read_with(cx, |this, cx| this.root(cx));
    let folder: PathBuf = library.collection_dir("ALP");
    editor.update_in(cx, |this, window, cx| this.switch_to(folder.clone(), window, cx));
    cx.run_until_parked();
    assert_eq!(editor.read_with(cx, |this, cx| this.root(cx)), before);
    assert!(notice(&editor, cx).starts_with("That folder is a deck collection, not a set"), "{}", notice(&editor, cx));
    assert!(!folder.join("card").exists(), "nothing written in it");
}

#[gpui_kit::test]
fn the_dialog_speaks_of_a_collection(cx: &mut TestAppContext) {
    let (_dir, _library, _view, cx) = two_collections(cx);
    let info = SetInfo {
        name: "Nordic".into(),
        remote: Some("https://github.com/fc-io/nordic.git".into()),
        kind: sync::kind::Kind::Collection,
        ..Default::default()
    };
    let dialog = cx.update(|window, cx| cx.new(|cx| GithubDialog::new(Mode::Share, info, window, cx)));
    assert_eq!(
        dialog.read_with(cx, |dialog, _| dialog.shared_line()),
        "This collection syncs with fc-io/nordic on GitHub."
    );
}
