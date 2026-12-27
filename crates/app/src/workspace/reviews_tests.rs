//! Review threads in the app: the card tab's Review view, its Send,
//! Resolve and Reopen, and the thread in Issues' flagged rows.

use card::reviews::{self, Author, Kind};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::tests::{card, workspace};
use super::{TabItem, Workspace};
use crate::card_tab::CardTab;
use crate::card_tab::review_view::ReviewAction;

fn anna() -> Author {
    Author { login: Some("anna".into()), name: Some("Anna".into()) }
}

fn tab(workspace: &Entity<Workspace>, path: &std::path::Path, cx: &mut VisualTestContext) -> Entity<CardTab> {
    workspace.read_with(cx, |this, cx| this.card_tab_for(path, cx).expect("the card's tab"))
}

fn texts(tab: &Entity<CardTab>, cx: &mut VisualTestContext) -> Vec<(String, String)> {
    tab.read_with(cx, |tab, _| tab.comments().iter().map(|c| (c.author(), c.text.clone())).collect())
}

/// Clicks the button `id`.
pub(super) fn press(id: &'static str, cx: &mut VisualTestContext) {
    let at = cx.update(|window, _| window.find(id)).bounds().center();
    cx.simulate_click(at, gpui_kit::Modifiers::default());
}

#[gpui_kit::test]
fn the_review_tab_lists_the_thread_and_send_writes_a_comment_by_its_author(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["alpha", "beta"], cx);
    let root = dir.path();
    let alpha = card(&workspace, "alpha", cx);
    reviews::write(root, &alpha, &anna(), "Too strong at {2}{W}?", 1_796_558_400, Kind::Comment).unwrap();
    workspace.update_in(cx, |this, window, cx| this.open_review(alpha.clone(), window, cx));
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |this, cx| this.shows_review(&alpha, cx)));
    let tab = tab(&workspace, &alpha, cx);
    assert_eq!(texts(&tab, cx), [("@anna".to_string(), "Too strong at {2}{W}?".to_string())]);
    assert_eq!(crate::card_tab::review_view::label(1), "Review 1");
    cx.update(|window, cx| window.render_frame(cx));

    // Typed and sent: a file of its own, by the account or git's user.name.
    tab.update_in(cx, |tab, window, cx| {
        let input = tab.review_input(window, cx);
        input.update(cx, |input, cx| input.set_value("Agreed: make it {3}{W}.\nOr drop flying.", window, cx));
        tab.send_comment(window, cx);
    });
    cx.run_until_parked();
    let thread = reviews::thread_of(root, &alpha);
    assert_eq!(thread.len(), 2);
    let sent = &thread[1];
    assert_eq!(sent.text, "Agreed: make it {3}{W}.\nOr drop flying.");
    let expected = cx.update(|_, cx| super::reviews::author(root, cx));
    assert_eq!((&sent.login, &sent.name), (&expected.login, &expected.name));
    assert!(sent.file.starts_with("reviews/alpha/"), "{}", sent.file);
    assert_eq!(texts(&tab, cx).len(), 2, "the tab reads its thread again");
    let input = tab.update_in(cx, |tab, window, cx| tab.review_input(window, cx));
    assert_eq!(input.read_with(cx, |input, _| input.value().to_string()), "", "the box empties");
    // The first comment on a card that wasn't flagged flags it.
    assert!(std::fs::read_to_string(&alpha).unwrap().contains("flag = true"));

    // Resolve clears the flag and says so in the thread; Reopen sets it.
    workspace.update_in(cx, |this, window, cx| this.review_action(alpha.clone(), &ReviewAction::Resolve, window, cx));
    cx.run_until_parked();
    assert!(!std::fs::read_to_string(&alpha).unwrap().contains("flag"));
    let thread = reviews::thread_of(root, &alpha);
    assert!(thread[2].resolves && thread[2].text.ends_with("resolved"), "{:?}", thread[2]);
    workspace.update_in(cx, |this, window, cx| this.review_action(alpha.clone(), &ReviewAction::Reopen, window, cx));
    cx.run_until_parked();
    assert!(std::fs::read_to_string(&alpha).unwrap().contains("flag = true"));
    assert!(reviews::thread_of(root, &alpha)[3].reopens);
    // Each is in the history as what it was.
    let log = workspace.read_with(cx, |this, _| {
        this.history
            .as_ref()
            .unwrap()
            .lock()
            .unwrap()
            .log(0, 10)
            .unwrap()
            .into_iter()
            .map(|c| c.entry.message)
            .collect::<Vec<_>>()
    });
    assert!(log.contains(&"Comment on card/alpha.toml".to_string()), "{log:?}");
    assert!(log.contains(&"Resolve card/alpha.toml".to_string()), "{log:?}");
}

#[gpui_kit::test]
fn a_comment_arriving_from_outside_shows_in_the_open_tab(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    let root = dir.path().to_path_buf();
    let alpha = card(&workspace, "alpha", cx);
    workspace.update_in(cx, |this, window, cx| this.open_review(alpha.clone(), window, cx));
    cx.run_until_parked();
    let tab = tab(&workspace, &alpha, cx);
    assert!(texts(&tab, cx).is_empty());
    // A sync brings Anna's comment: the watcher names its file.
    let file = reviews::write(&root, &alpha, &anna(), "Synced in", 1_796_558_400, Kind::Comment).unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed([file].into(), window, cx));
    cx.run_until_parked();
    assert_eq!(texts(&tab, cx), [("@anna".to_string(), "Synced in".to_string())]);
}

#[gpui_kit::test]
fn issues_rows_show_the_cost_and_the_last_comments_cut(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    let root = dir.path();
    let alpha = card(&workspace, "alpha", cx);
    std::fs::write(&alpha, "name = \"alpha\"\nmana_cost = \"{1}{U}{U}\"\ntype_line = \"Creature\"\nflag = true\n")
        .unwrap();
    let mut changed = std::collections::HashSet::from([alpha.clone()]);
    for (n, text) in ["First", "Second", &"long ".repeat(50)].into_iter().enumerate() {
        changed.insert(reviews::write(root, &alpha, &anna(), text, 1_796_558_400 + n as i64, Kind::Comment).unwrap());
    }
    workspace.update_in(cx, |this, window, cx| {
        this.files_changed(changed, window, cx);
        this.open_issues(window, cx);
    });
    cx.run_until_parked();
    let issues = workspace
        .read_with(cx, |this, _| {
            this.all_items().find_map(|tab| match tab {
                TabItem::Issues(view) => Some(view.clone()),
                _ => None,
            })
        })
        .unwrap();
    let flagged = issues.read_with(cx, |view, _| view.flagged().to_vec());
    assert_eq!(flagged.len(), 1);
    let row = &flagged[0];
    assert_eq!((row.cost.as_str(), row.count), ("{1}{U}{U}", 3));
    let shown: Vec<&str> = row.comments.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[0], "Second");
    assert!(shown[1].ends_with('…'));
    assert_eq!(shown.iter().map(|text| text.chars().count()).sum::<usize>(), reviews::PREVIEW_CHARS);
    // Drawn without trouble.
    cx.update(|window, cx| window.render_frame(cx));
}

#[gpui_kit::test]
fn flagging_with_a_note_writes_the_first_comment(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["alpha", "beta"], cx);
    let root = dir.path();
    let (alpha, beta) = (card(&workspace, "alpha", cx), card(&workspace, "beta", cx));
    workspace.update_in(cx, |this, window, cx| {
        this.set_flags(&[alpha.clone(), beta.clone()], Some(" Too strong at 3 mana? "), window, cx)
    });
    cx.run_until_parked();
    let me = cx.update(|_, cx| super::reviews::author(root, cx));
    for path in [&alpha, &beta] {
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.contains("flag = true\n"), "{text}");
        let thread = reviews::thread_of(root, path);
        assert_eq!(thread.len(), 1);
        assert_eq!(
            (thread[0].text.as_str(), &thread[0].login, &thread[0].name),
            ("Too strong at 3 mana?", &me.login, &me.name)
        );
        assert!(!thread[0].is_system());
    }
    // Without a note: only the flag.
    workspace.update_in(cx, |this, window, cx| {
        this.set_flags(std::slice::from_ref(&alpha), None, window, cx);
        this.set_flags(std::slice::from_ref(&alpha), Some(""), window, cx);
    });
    cx.run_until_parked();
    assert_eq!(reviews::thread_of(root, &alpha).len(), 1);
    assert!(std::fs::read_to_string(&alpha).unwrap().contains("flag = true"));

    // Flag for Review… on a flagged card: its Review view to reply in
    // (`show_review` puts the cursor in the box), no prompt.
    let before = cx.update(|window, cx| window.focused(cx));
    workspace.update_in(cx, |this, window, cx| this.flag_for_review(vec![alpha.clone()], window, cx));
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |this, cx| this.shows_review(&alpha, cx)));
    assert!(workspace.read_with(cx, |this, _| this.palette.is_none()));
    assert_ne!(cx.update(|window, cx| window.focused(cx)), before, "the reply box has the keys");
    cx.update(|window, cx| window.render_frame(cx));
}

#[gpui_kit::test]
fn an_older_apps_flag_note_moves_into_the_thread(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    let root = dir.path().to_path_buf();
    let alpha = card(&workspace, "alpha", cx);
    std::fs::write(&alpha, "name = \"alpha\"\nflag = \"Too cheap?\"\n").unwrap();
    // As on opening the set and after a sync brings card files in.
    workspace.update(cx, |this, cx| this.migrate_flag_notes(cx));
    cx.run_until_parked();
    for _ in 0..50 {
        if !reviews::thread_of(&root, &alpha).is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        cx.run_until_parked();
    }
    let thread = reviews::thread_of(&root, &alpha);
    assert_eq!(thread.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["Too cheap?"]);
    assert!(thread[0].file.contains("-flag-"), "{}", thread[0].file);
    assert_eq!(std::fs::read_to_string(&alpha).unwrap(), "name = \"alpha\"\nflag = true\n");
}

fn comment(login: Option<&str>, name: Option<&str>) -> reviews::Comment {
    reviews::Comment { login: login.map(Into::into), name: name.map(Into::into), ..Default::default() }
}

#[test]
fn signed_in_own_comments_are_the_same_login() {
    let me = Author { login: Some("Fredrik".into()), name: Some("Fredrik C".into()) };
    assert!(super::reviews::is_own(&comment(Some("fredrik"), None), &me), "logins in any case");
    assert!(!super::reviews::is_own(&comment(Some("anna"), Some("Fredrik C")), &me));
    // Written before signing in: by name only, not the account's.
    assert!(!super::reviews::is_own(&comment(None, Some("Fredrik C")), &me));
}

#[test]
fn signed_out_own_comments_are_the_same_name_without_a_login() {
    let me = Author { login: None, name: Some("Fredrik".into()) };
    assert!(super::reviews::is_own(&comment(None, Some("Fredrik")), &me));
    assert!(!super::reviews::is_own(&comment(None, Some("Anna")), &me));
    assert!(!super::reviews::is_own(&comment(Some("fredrik"), Some("Fredrik")), &me), "an account's is theirs");
    let you = Author::default();
    assert!(super::reviews::is_own(&comment(None, None), &you), "both \"You\"");
    assert!(!super::reviews::is_own(&comment(None, Some("Anna")), &you));
}

#[gpui_kit::test]
fn own_comments_sit_right_and_others_left(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    let root = dir.path();
    let alpha = card(&workspace, "alpha", cx);
    let me = cx.update(|_, cx| super::reviews::author(root, cx));
    reviews::write(root, &alpha, &anna(), "Too strong at {2}{W}?", 1_796_558_400, Kind::Comment).unwrap();
    reviews::write(root, &alpha, &me, "Agreed, {3}{W} then.", 1_796_558_460, Kind::Comment).unwrap();
    workspace.update_in(cx, |this, window, cx| this.open_review(alpha.clone(), window, cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let other = cx.update(|window, _| window.find(("review-bubble", 0usize))).bounds();
    let own = cx.update(|window, _| window.find(("review-bubble", 1usize))).bounds();
    assert!(own.left() > other.left(), "own {own:?}, other {other:?}");
    assert!(own.right() > other.right(), "own {own:?}, other {other:?}");
}

/// The git user name comes from the set's git config as it is now: set,
/// changed, and the app's default for shared sets (no name).
#[test]
fn the_git_user_name_follows_the_sets_git_config() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| {
        let status = std::process::Command::new("git").args(args).current_dir(root).output().unwrap().status;
        assert!(status.success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    git(&["config", "user.name", "Ada"]);
    assert_eq!(super::reviews::git_user_name(root).as_deref(), Some("Ada"));
    let asked = || super::reviews::ASKED_GIT.lock().unwrap().iter().filter(|dir| *dir == root).count();
    let before = asked();
    assert_eq!(super::reviews::git_user_name(root).as_deref(), Some("Ada"), "asked again");
    assert_eq!(asked(), before, "kept while the config is as it was: git isn't run again");
    git(&["config", "user.name", "Grace Hopper"]);
    assert_eq!(super::reviews::git_user_name(root).as_deref(), Some("Grace Hopper"));
    git(&["config", "user.name", card::history::DEFAULT_NAME]);
    assert_eq!(super::reviews::git_user_name(root), None);
    // A folder of its own in the set, as git finds the set's repository from it.
    std::fs::create_dir(root.join("card")).unwrap();
    git(&["config", "user.name", "Lin"]);
    assert_eq!(super::reviews::git_user_name(&root.join("card")).as_deref(), Some("Lin"));
}

/// What a card's flag and thread are around its Review view, which a
/// constructed deck's follow (`constructed/reviews_tests.rs`): the view
/// beside History, the flag on the tab, in the tree and in the menus, the
/// last comments in its sidebar, and a copy flagged without the thread.
#[gpui_kit::test]
fn a_flagged_card_is_marked_wherever_it_is_listed_and_its_copy_starts_no_thread(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    let root = dir.path();
    let alpha = card(&workspace, "alpha", cx);
    workspace.update_in(cx, |this, window, cx| this.open_path(alpha.clone(), window, cx));
    cx.run_until_parked();
    let tab = tab(&workspace, &alpha, cx);
    assert!(!tab.read_with(cx, |tab, cx| tab.is_flagged(cx)));
    workspace.update_in(cx, |this, window, cx| {
        this.set_flags(std::slice::from_ref(&alpha), Some("Too strong?"), window, cx)
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    press("view-review", cx);
    workspace.read_with(cx, |this, cx| {
        assert!(this.shows_review(&alpha, cx));
        assert!(tab.read(cx).is_flagged(cx));
        assert!(this.search.flag(&alpha).unwrap().ends_with(": Too strong?"));
        assert!(this.menu_state(cx).card.flagged);
        let flagged = super::tree_filter::Query::parse("flag:strong").unwrap();
        assert_eq!(this.search.rows(&flagged, &Default::default()).1, 1);
    });
    workspace.update_in(cx, |this, window, cx| this.duplicate_card(alpha.clone(), window, cx));
    cx.run_until_parked();
    let copy = workspace.read_with(cx, |this, cx| this.active_path(cx).unwrap());
    assert_ne!(copy, alpha);
    assert!(std::fs::read_to_string(&copy).unwrap().contains("flag = true"));
    assert!(reviews::thread_of(root, &copy).is_empty());
}

/// The sidebar's flag box keeps its count inside its padding, however many
/// comments: a card's and a deck's, which are drawn by the same code.
pub(super) fn assert_flag_count_fits(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.render_frame(cx));
    let frame = cx.update(|window, _| window.find("sidebar-flag")).bounds();
    let count = cx.update(|window, _| window.find("sidebar-flag-count")).bounds();
    let edge = gpui_kit::px(6.);
    assert!(count.left() >= frame.left() + edge && count.right() <= frame.right() - edge, "{count:?} in {frame:?}");
    assert!(count.top() >= frame.top() && count.bottom() <= frame.bottom(), "{count:?} in {frame:?}");
}

#[gpui_kit::test]
fn a_flagged_cards_comment_count_stays_inside_its_box(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    let alpha = card(&workspace, "alpha", cx);
    workspace.update_in(cx, |this, window, cx| {
        this.open_path(alpha.clone(), window, cx);
        this.set_flags(std::slice::from_ref(&alpha), Some("One"), window, cx);
    });
    cx.run_until_parked();
    assert_flag_count_fits(cx);
    for n in 0..11 {
        reviews::write(dir.path(), &alpha, &anna(), "More", 1_796_558_400 + n, Kind::Comment).unwrap();
    }
    workspace.update(cx, |this, cx| this.reviews_changed(cx));
    cx.run_until_parked();
    assert_flag_count_fits(cx);
}
