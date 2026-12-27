//! A computer without git, with one too old, and one it is installed on
//! while the app runs (`card::git_check::StandIn`), with real clicks.

use std::path::{Path, PathBuf};

use card::git_check::{Act, Git, Machine, StandIn, Version, write_git};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext};

use super::super::Workspace;
use super::super::tests::workspace;
use super::super::timeline::OpenHistory;
use crate::card_tab::CardView;
use crate::github::dialog::Mode;

const FINE: Version = Version(2, 45, 1);
const OLD: Version = Version(2, 34, 1);

/// An empty folder for the computer's only git, and one of a set.
fn computer(dir: &Path) -> (PathBuf, PathBuf, StandIn) {
    let (bin, root) = (dir.join("bin"), dir.join("set"));
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Alone\"\ncode = \"ALN\"\n").unwrap();
    std::fs::write(root.join("card/bear.toml"), "name = \"Bear\"\n").unwrap();
    let computer = StandIn::with_path(&bin);
    (bin, card::platform::canonical(&root).unwrap(), computer)
}

fn open(workspace: &Entity<Workspace>, root: &Path, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |this, window, cx| this.switch_to(root.to_path_buf(), window, cx));
    // No watcher: its thread would wake the test's scheduler.
    workspace.update(cx, |this, _| (this._watcher, this._watch_task) = (None, None));
    draw(cx);
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
}

fn there(id: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(id).is_some()
}

fn button(id: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.try_find(id)).is_some()
}

/// A press of the mouse on the button `id`.
fn click(id: &'static str, cx: &mut VisualTestContext) {
    let at = cx.update(|window, _| window.find(id).bounds().center());
    cx.simulate_click(at, Modifiers::default());
    draw(cx);
}

fn messages(root: &Path) -> Vec<(String, card::history::Author)> {
    let history = card::history::History::open(root).unwrap();
    history.log(0, 20).unwrap().into_iter().map(|commit| (commit.entry.message, commit.entry.author)).collect()
}

#[gpui_kit::test]
fn without_git_every_page_says_so_and_the_history_starts_once_it_is_there(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (bin, root, _computer) = computer(dir.path());
    let (workspace, cx, _other) = workspace(&["alpha"], cx);
    open(&workspace, &root, cx);
    // On the first start, before anything failed, and not overwritten.
    assert!(there("git-banner", cx));
    assert!(workspace.read_with(cx, |this, _| this.history.is_none()));

    // Set History, by its command; Set News; the card's History.
    cx.dispatch_action(OpenHistory);
    draw(cx);
    assert!(there("timeline-git", cx), "not Loading… for good");
    workspace.update_in(cx, |this, window, cx| this.open_news(window, cx));
    draw(cx);
    assert!(there("news-git", cx));
    let bear = root.join("card/bear.toml");
    workspace.update_in(cx, |this, window, cx| {
        this.open_path(bear.clone(), window, cx);
        let tab = this.card_tab_for(&bear, cx).unwrap();
        tab.update(cx, |tab, cx| tab.set_view(CardView::History, window, cx));
    });
    draw(cx);
    assert!(there("history-git", cx), "not No versions yet");

    // Sharing and opening say it before they ask to sign in.
    for mode in [Mode::Share, Mode::Open] {
        workspace.update_in(cx, |this, window, cx| this.open_github_dialog(mode, window, cx));
        draw(cx);
        assert!(there("github-git", cx), "{mode:?}");
        workspace.update(cx, |this, cx| {
            this.sync.dialog = None;
            cx.notify();
        });
    }
    draw(cx);

    // An edit is saved, and stays when Check Again finds nothing new.
    workspace.update_in(cx, |this, window, cx| this.write_text(&bear, "name = \"Bear\"\npower = \"2\"\n", window, cx));
    std::fs::write(root.join("card/wolf.toml"), "name = \"Wolf\"\n").unwrap();
    assert!(std::fs::read_to_string(&bear).unwrap().contains("power"));
    click("history-git-check", cx);
    assert!(there("history-git", cx));

    // Installed.
    write_git(&bin, FINE);
    click("git-notice-check", cx);
    assert!(!there("git-banner", cx) && !there("history-git", cx));
    draw(cx);
    let messages = messages(&root);
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert_eq!(messages[0].1, card::history::Author::You);
    let history = card::history::History::open(&root).unwrap();
    assert!(history.changed_files().unwrap().is_empty(), "all of it is recorded");
    let text = history.file_at("HEAD", "card/bear.toml").unwrap().unwrap();
    assert!(String::from_utf8(text).unwrap().contains("power"));
    assert!(history.file_at("HEAD", "card/wolf.toml").unwrap().is_some());
    // And listed where it was missing, without opening anything again.
    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(&bear, cx).unwrap());
    assert_eq!(tab.read_with(cx, |tab, _| tab.history_state().entries.len()), 1);
}

/// A set with a history, opened on a computer that lost its git: edits
/// made then are the next version, named by their files; coming back to
/// the window is enough.
#[gpui_kit::test]
fn coming_back_to_the_window_finds_git_and_records_the_edits(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (bin, root, _computer) = computer(dir.path());
    write_git(&bin, FINE);
    card::history::History::open(&root).unwrap().commit("Before").unwrap();
    std::fs::remove_file(bin.join("git")).unwrap();
    let (workspace, cx, _other) = workspace(&["alpha"], cx);
    open(&workspace, &root, cx);
    cx.dispatch_action(OpenHistory);
    draw(cx);
    assert!(there("timeline-git", cx));
    std::fs::write(root.join("card/bear.toml"), "name = \"Bear\"\npower = \"3\"\n").unwrap();

    write_git(&bin, FINE);
    draw(cx);
    assert!(there("git-banner", cx), "nobody looked yet");
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    draw(cx);
    assert!(!there("git-banner", cx) && !there("timeline-git", cx));
    let messages: Vec<String> = messages(&root).into_iter().map(|(message, _)| message).collect();
    assert_eq!(messages, ["Edit card/bear.toml", "Before"]);
}

#[gpui_kit::test]
fn with_an_old_git_the_history_works_and_sharing_says_which_is_needed(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (bin, root, _computer) = computer(dir.path());
    write_git(&bin, OLD);
    let (workspace, cx, _other) = workspace(&["alpha"], cx);
    open(&workspace, &root, cx);
    assert!(there("git-banner", cx));
    assert_eq!(messages(&root).len(), 1, "the history works");
    cx.dispatch_action(OpenHistory);
    draw(cx);
    assert!(!there("timeline-git", cx));

    // Put away: for this version alone.
    click("git-notice-not-now", cx);
    assert!(!there("git-banner", cx));
    // Sharing still says it.
    workspace.update_in(cx, |this, window, cx| this.sync_clicked(&root, window, cx));
    draw(cx);
    assert!(there("github-git", cx));
    click("github-git-check", cx);
    assert!(!there("git-banner", cx), "the same problem stays put away");
    std::fs::remove_file(bin.join("git")).unwrap();
    write_git(&bin, Version(2, 37, 0));
    click("github-git-check", cx);
    assert!(there("git-banner", cx), "another too old is another problem");
    std::fs::remove_file(bin.join("git")).unwrap();
    write_git(&bin, FINE);
    click("github-git-check", cx);
    assert!(!there("git-banner", cx) && !there("github-git", cx));
    assert!(workspace.read_with(cx, |this, _| this.sync.dialog.is_some()), "the dialog goes on");
}

/// macOS's stand-in git: never run, and Apple's installer only on a click.
#[gpui_kit::test]
fn apples_installer_opens_on_a_click_only(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (bin, root, _) = computer(dir.path());
    write_git(&bin, FINE);
    let gone = bin.join("no-xcode-select");
    let machine = Machine { path: Some(bin.clone().into()), apple: Some((bin.join("git"), gone)), places: vec![] };
    let _computer = StandIn::new(machine);
    let (workspace, cx, _other) = workspace(&["alpha"], cx);
    open(&workspace, &root, cx);
    assert!(there("git-banner", cx));
    assert_eq!(cx.update(|_, cx| crate::git_notice::known(cx).cloned()), Some(Git::Stub));
    let opened = |cx: &mut VisualTestContext| cx.update(|_, _| crate::git_notice::acts());
    assert_eq!(opened(cx), []);
    if cfg!(target_os = "macos") {
        click("git-notice-act", cx);
        assert_eq!(opened(cx), [Act::AppleInstaller]);
    }
}

#[gpui_kit::test]
fn a_fine_git_shows_nothing(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (bin, root, _computer) = computer(dir.path());
    write_git(&bin, FINE);
    let (workspace, cx, _other) = workspace(&["alpha"], cx);
    open(&workspace, &root, cx);
    assert!(!there("git-banner", cx) && !button("git-notice-check", cx));
    assert_eq!(messages(&root).len(), 1);
}
