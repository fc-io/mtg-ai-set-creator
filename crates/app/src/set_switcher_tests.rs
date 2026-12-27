//! The set switcher on its own: rows, keys and what it emits.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::{SetSwitcher, SwitcherEvent};
use crate::recent::{RecentSet, RecentSets};

fn set(root: &Path, folder: &str, name: &str, code: &str, cards: usize) -> RecentSet {
    let path = root.join(folder);
    std::fs::create_dir_all(path.join("card")).unwrap();
    std::fs::write(path.join("set.toml"), format!("name = \"{name}\"\n")).unwrap();
    for n in 0..cards {
        std::fs::write(path.join("card").join(format!("c{n}.toml")), "name = \"C\"\n").unwrap();
    }
    RecentSet { path, name: name.into(), code: code.into(), last_opened: 0 }
}

type Events = Rc<RefCell<Vec<String>>>;

/// A folder for a test's sets named without random letters: the switcher
/// matches what's typed in a set's whole path too, so a temp folder's
/// random name (`.tmpgX0nQ2`) could make "gone" find `…/bread` (its g, o
/// and n, then bread's e).
fn sets_folder() -> tempfile::TempDir {
    folder_named("switcher")
}

/// [`sets_folder`], its name starting with `prefix`: the process's id and
/// a count after it, so no letter is left to chance.
fn folder_named(prefix: &str) -> tempfile::TempDir {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    tempfile::Builder::new()
        .prefix(&format!("{prefix}-{}-{n}", std::process::id()))
        .rand_bytes(0)
        .tempdir_in(sets_root())
        .unwrap()
}

/// What the tests type that no set should find by the folder they're in.
const QUERIES: [&str; 6] = ["gone", "bjb", "jara brod", "sample", "github", "zzzz"];

/// Where the tests' folders go: `/tmp` where there is one, not `TMPDIR`,
/// whose path can hold what's typed (an agent's
/// `…/mtg-ai-set-creator/.openclaw/tmp` has "gone"'s g, o and n and
/// "sample"'s s, a, m, p and l). Checked, so a folder that would match
/// fails here and says why rather than in a test's list.
fn sets_root() -> PathBuf {
    let tmp = Path::new("/tmp");
    let root = if cfg!(unix) && tmp.is_dir() { tmp.to_path_buf() } else { std::env::temp_dir() };
    let shown = root.display().to_string();
    for query in QUERIES {
        assert!(
            crate::palette::fuzzy::fuzzy_match(query, &shown).is_none(),
            "the tests' sets folder {shown} has the letters of {query:?}, so every set would match it"
        );
    }
    root
}

/// A switcher over three sets (the first open, the last with no folder),
/// and what it emits.
fn open(
    cx: &mut TestAppContext,
) -> (Entity<SetSwitcher>, &mut VisualTestContext, Events, Vec<PathBuf>, tempfile::TempDir) {
    open_in(sets_folder(), cx)
}

/// [`open`] with the sets in `dir`.
fn open_in(
    dir: tempfile::TempDir,
    cx: &mut TestAppContext,
) -> (Entity<SetSwitcher>, &mut VisualTestContext, Events, Vec<PathBuf>, tempfile::TempDir) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let alpha = set(dir.path(), "alpha", "Alpha", "ALP", 2);
    let bread = set(dir.path(), "bread", "Bjära Bröd", "BJB", 1);
    let gone = RecentSet { path: dir.path().join("gone"), name: "Gone".into(), code: "GON".into(), last_opened: 0 };
    let paths = vec![alpha.path.clone(), bread.path.clone(), gone.path.clone()];
    let recent = RecentSets { sets: vec![alpha.clone(), bread, gone] };
    let mut switcher = None;
    let window = cx.add_window(|window, cx| {
        let view = cx.new(|cx| SetSwitcher::with_recent(alpha.path.clone(), recent, window, cx));
        switcher = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let switcher = switcher.unwrap();
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    let events: Events = Rc::default();
    let sink = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&switcher, move |_, event: &SwitcherEvent, _| {
            sink.borrow_mut().push(match event {
                SwitcherEvent::Open { path, new_window } => {
                    format!("open {} new_window={new_window}", path.file_name().unwrap().to_string_lossy())
                }
                SwitcherEvent::OpenFolder => "open folder".into(),
                SwitcherEvent::NewSet => "new set".into(),
                SwitcherEvent::AddMagicSet => "add magic set".into(),
                SwitcherEvent::OpenSample => "open sample".into(),
                SwitcherEvent::OpenFromGitHub => "open from github".into(),
                SwitcherEvent::ShareOnGitHub => "share".into(),
                SwitcherEvent::Dismiss => "dismiss".into(),
            })
        })
        .detach()
    });
    cx.update(|window, cx| window.render_frame(cx));
    (switcher, cx, events, paths, dir)
}

fn type_query(switcher: &Entity<SetSwitcher>, query: &str, cx: &mut VisualTestContext) -> Vec<String> {
    let input = switcher.read_with(cx, |this, _| this.query.clone());
    input.update_in(cx, |input, window, cx| input.set_value("", window, cx));
    cx.simulate_input(query);
    cx.run_until_parked();
    switcher.read_with(cx, |this, _| this.shown())
}

fn selected(switcher: &Entity<SetSwitcher>, cx: &mut VisualTestContext) -> usize {
    switcher.read_with(cx, |this, _| this.selected)
}

#[gpui_kit::test]
fn lists_the_sets_then_the_commands_and_starts_on_the_next_set(cx: &mut TestAppContext) {
    let (switcher, cx, events, _, _dir) = open(cx);
    let all = switcher.read_with(cx, |this, _| this.shown());
    assert_eq!(
        all,
        [
            "Alpha",
            "Bjära Bröd",
            "Gone",
            "Open Folder…",
            "New Set…",
            "Add Magic Set…",
            "Open Sample Set",
            "Open from GitHub…",
            "Share This Set on GitHub…"
        ]
    );
    let cards = switcher.read_with(cx, |this, _| this.items.iter().map(|item| item.cards).collect::<Vec<_>>());
    assert_eq!(cards, [Some(2), Some(1), None]);
    // The open set is first: Enter goes to the one before it.
    assert_eq!(selected(&switcher, cx), 1);
    cx.simulate_keystrokes("enter");
    assert_eq!(events.borrow().as_slice(), ["open bread new_window=false"]);
    assert_eq!(type_query(&switcher, "bread", cx), ["Bjära Bröd"]);
    cx.simulate_keystrokes("secondary-enter");
    assert_eq!(events.borrow().last().unwrap(), "open bread new_window=true");
    cx.simulate_keystrokes("escape");
    assert_eq!(events.borrow().last().unwrap(), "dismiss");
}

#[gpui_kit::test]
fn arrows_wrap_and_a_missing_set_does_not_open(cx: &mut TestAppContext) {
    let (switcher, cx, events, _, _dir) = open(cx);
    cx.simulate_keystrokes("up up");
    assert_eq!(selected(&switcher, cx), 8, "up from the first row wraps to the last");
    cx.simulate_keystrokes("down");
    assert_eq!(selected(&switcher, cx), 0);
    cx.simulate_keystrokes("ctrl-n ctrl-n ctrl-n");
    assert_eq!(selected(&switcher, cx), 3);
    cx.simulate_keystrokes("enter");
    assert_eq!(events.borrow().as_slice(), ["open folder"]);
    assert_eq!(type_query(&switcher, "gone", cx), ["Gone"]);
    cx.simulate_keystrokes("enter");
    assert_eq!(events.borrow().len(), 1, "the missing set doesn't open: {:?}", events.borrow());
}

/// What made `arrows_wrap_and_a_missing_set_does_not_open` fail now and
/// then: a set whose folder's path has the letters typed comes too, after
/// the one whose name has them, and Enter takes the name's.
#[gpui_kit::test]
fn a_set_named_as_typed_comes_before_one_found_by_its_path(cx: &mut TestAppContext) {
    // The folder's g, o and n, then bread's e: not alpha's, which a random
    // letter after "gon" would now and then give an e to find.
    let (switcher, cx, events, _, _dir) = open_in(folder_named("gon"), cx);
    assert_eq!(type_query(&switcher, "gone", cx), ["Gone", "Bjära Bröd"]);
    cx.simulate_keystrokes("enter");
    assert!(events.borrow().is_empty(), "the missing set doesn't open: {:?}", events.borrow());
}

#[gpui_kit::test]
fn typing_filters_sets_and_commands(cx: &mut TestAppContext) {
    let (switcher, cx, events, _, _dir) = open(cx);
    assert_eq!(type_query(&switcher, "bjb", cx), ["Bjära Bröd"]);
    assert_eq!(selected(&switcher, cx), 0);
    cx.simulate_keystrokes("enter");
    assert_eq!(events.borrow().as_slice(), ["open bread new_window=false"]);
    // Accents fold, as in the palette.
    assert_eq!(type_query(&switcher, "jara brod", cx), ["Bjära Bröd"]);
    assert_eq!(type_query(&switcher, "sample", cx), ["Open Sample Set"]);
    assert_eq!(type_query(&switcher, "github", cx), ["Open from GitHub…", "Share This Set on GitHub…"]);
    assert!(type_query(&switcher, "zzzz", cx).is_empty());
}

#[gpui_kit::test]
fn removing_a_set_keeps_the_others(cx: &mut TestAppContext) {
    let (switcher, cx, _, _, _dir) = open(cx);
    switcher.update(cx, |this, cx| this.remove(2, cx));
    let shown = switcher.read_with(cx, |this, _| this.shown());
    assert_eq!(shown[..3], ["Alpha", "Bjära Bröd", "Open Folder…"]);
    let cards = switcher.read_with(cx, |this, _| this.items.iter().map(|item| item.cards).collect::<Vec<_>>());
    assert_eq!(cards, [Some(2), Some(1)]);
}
