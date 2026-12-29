use super::super::{DraftView, Page};
use card::draft::{Draft, store};
use gpui_kit::{AppContext as _, Entity, TestAppContext};
use std::fs;
use std::path::{Path, PathBuf};

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A set with one card and its art, recorded in its history.
fn new_set(root: &Path) {
    write(root, "set.toml", "name = 'Test'\n");
    write(root, "card/bear.toml", "name = 'Bear'\n");
    write(root, "card art/Bear.png", "old bear");
    card::history::History::open(root).unwrap().commit("Snapshot").unwrap();
}

/// A draft of the set's one card, not yet pinned. Its LLM bots keep it
/// paused when it is resumed, so no bot picks in these tests.
fn draft() -> Draft {
    let mut d = Draft { id: store::new_id(), model: "Test".into(), ..Default::default() };
    d.deal.cards.insert("bear".into(), card::Card::named("Bear"));
    d.deal.copies = vec!["bear".into(); 24];
    d.deal.packs = (0..24).map(|i| vec![i]).collect();
    d
}

/// [`draft`], pinned as the app pins one, and saved.
fn pinned_draft(root: &Path) -> Draft {
    new_set(root);
    let mut d = draft();
    d.deal.commit = card::frozen::pin(root, &d.deal.cards).commit();
    assert!(d.deal.commit.is_some());
    store::save(root, &d).unwrap();
    d
}

fn snapshot(root: &Path, d: &Draft) -> PathBuf {
    root.join(card::frozen::snapshot::DIR).join(d.deal.commit.as_deref().unwrap())
}

/// Resumes the saved draft `d`, as the lobby's Resume does.
fn resume(cx: &mut TestAppContext, root: &Path, d: &Draft) -> Entity<DraftView> {
    let view = cx.new(|cx| DraftView::in_pane(crate::draft_view::Part::Lobby, root.to_owned(), None, cx));
    view.update(cx, |v, cx| {
        v.activate(store::read(root, &d.id).unwrap(), true);
        assert_eq!(v.card_root(d), root, "drawn from the set until its version is read");
        v.drive(cx);
    });
    cx.run_until_parked();
    view
}

#[gpui_kit::test]
fn a_draft_opened_after_its_cards_art_changed_draws_from_the_snapshot(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let d = pinned_draft(root);
    write(root, "card art/Bear.png", "new bear");
    let view = resume(cx, root, &d);
    view.update(cx, |v, _| {
        assert_eq!(v.card_root(&d), snapshot(root, &d));
        assert_eq!(fs::read_to_string(v.card_root(&d).join("card art/Bear.png")).unwrap(), "old bear");
        assert_eq!(v.frozen_note(&d), None);
        // Any other draft is drawn from the set, as before.
        let other = Draft { id: store::new_id(), ..d.clone() };
        assert_eq!(v.card_root(&other), root);
    });
}

#[gpui_kit::test]
fn the_open_draft_keeps_its_art_when_the_file_changes_while_drafting(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let d = pinned_draft(root);
    let view = resume(cx, root, &d);
    view.update(cx, |v, _| assert_eq!(v.card_root(&d), root, "nothing changed: drawn from the set"));
    write(root, "card art/Bear.png", "new bear");
    view.update(cx, |v, cx| v.files_changed(&[root.join("card art/Bear.png")].into(), None, false, cx));
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert_eq!(v.card_root(&d), snapshot(root, &d));
        assert_eq!(fs::read_to_string(v.card_root(&d).join("card art/Bear.png")).unwrap(), "old bear");
    });
}

#[gpui_kit::test]
fn an_unpinned_draft_says_so_once_its_version_is_read(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    new_set(root);
    let d = draft();
    store::save(root, &d).unwrap();
    let view = cx.new(|cx| DraftView::in_pane(crate::draft_view::Part::Lobby, root.to_owned(), None, cx));
    view.update(cx, |v, cx| {
        v.activate(store::read(root, &d.id).unwrap(), true);
        assert_eq!(v.frozen_note(&d), None, "not known yet");
        v.drive(cx);
    });
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert!(v.frozen_note(&d).is_some_and(|note| note.starts_with(card::frozen::NOT_PINNED)));
        assert_eq!(v.card_root(&d), root);
    });
}

/// Setup with `d`'s deal ready to start, dealing in the background as
/// the app does.
fn setup(cx: &mut TestAppContext, root: &Path, d: &Draft) -> Entity<DraftView> {
    let view = cx.new(|cx| DraftView::in_pane(crate::draft_view::Part::Lobby, root.to_owned(), None, cx));
    view.update(cx, |v, _| {
        v.frozen.background = true;
        v.navigate(Page::Lobby);
        v.preview = Some(d.deal.clone());
        v.local = true;
    });
    view
}

fn saved(root: &Path) -> Vec<Draft> {
    store::load(root).unwrap()
}

#[gpui_kit::test]
fn a_new_draft_is_pinned_in_the_background_and_starts_once(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    new_set(root);
    write(root, "card art/Bear.png", "painted bear");
    let view = setup(cx, root, &draft());
    view.update(cx, |v, cx| {
        v.start(cx).unwrap();
        assert!(v.dealing() && v.current.is_none());
        assert_eq!(v.notice, "Dealing…");
        v.start(cx).unwrap();
    });
    assert!(saved(root).is_empty(), "nothing is saved before it is pinned");
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert!(!v.dealing() && v.notice.is_empty());
        let d = v.current.clone().expect("dealt");
        assert_eq!(v.page, Page::Table);
        let commit = d.deal.commit.clone().expect("pinned");
        let history = card::history::History::open(root).unwrap();
        assert_eq!(history.file_at(&commit, "card art/Bear.png").unwrap().unwrap(), b"painted bear");
    });
    let drafts = saved(root);
    assert_eq!(drafts.len(), 1, "a second Start did nothing");
    assert!(drafts[0].deal.commit.is_some());
}

#[gpui_kit::test]
fn a_draft_still_dealing_when_setup_is_left_is_dropped(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    new_set(root);
    let view = setup(cx, root, &draft());
    view.update(cx, |v, cx| {
        v.start(cx).unwrap();
        v.navigate(Page::Lobby);
    });
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert!(!v.dealing() && v.current.is_none());
        assert_eq!(v.page, Page::Lobby);
    });
    assert!(saved(root).is_empty());
}

#[gpui_kit::test]
fn a_draft_dealt_in_the_background_keeps_its_art_when_the_file_changes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    new_set(root);
    // Pinned, saved and opened in the background, as the app deals.
    let view = setup(cx, root, &draft());
    view.update(cx, |v, cx| v.start(cx).unwrap());
    cx.run_until_parked();
    let d = view.read_with(cx, |v, _| v.current.clone().expect("dealt"));
    assert!(d.deal.commit.is_some());
    view.update(cx, |v, _| assert_eq!(v.card_root(&d), root, "nothing changed: drawn from the set"));
    write(root, "card art/Bear.png", "new bear");
    view.update(cx, |v, cx| v.files_changed(&[root.join("card art/Bear.png")].into(), None, false, cx));
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert_eq!(v.card_root(&d), snapshot(root, &d));
        assert_eq!(fs::read_to_string(v.card_root(&d).join("card art/Bear.png")).unwrap(), "old bear");
    });
}

#[gpui_kit::test]
fn a_change_while_the_drafts_version_is_read_starts_no_second_read(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let d = pinned_draft(root);
    let view = cx.new(|cx| DraftView::in_pane(crate::draft_view::Part::Lobby, root.to_owned(), None, cx));
    view.update(cx, |v, cx| {
        v.activate(store::read(root, &d.id).unwrap(), true);
        v.drive(cx);
        let reads = v.frozen.generation;
        // A pick saves the draft's file, and the art is painted, while its
        // version is read (which may be downloading old versions).
        write(root, "card art/Bear.png", "new bear");
        let changed = [root.join(format!("drafts/{}.json", d.id)), root.join("card art/Bear.png")];
        v.files_changed(&changed.into(), None, false, cx);
        assert_eq!(v.frozen.generation, reads, "no second read while one runs");
    });
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert_eq!(v.card_root(&d), snapshot(root, &d));
        assert_eq!(fs::read_to_string(v.card_root(&d).join("card art/Bear.png")).unwrap(), "old bear");
    });
}

/// A deal finishing in the background clears its own "Dealing…" only:
/// a notice that took its place since (of something done meanwhile) stays.
#[gpui_kit::test]
fn a_background_deal_never_clears_another_notice(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    new_set(root);
    let view = setup(cx, root, &draft());
    view.update(cx, |v, cx| {
        v.start(cx).unwrap();
        v.navigate(Page::Lobby);
        v.notice = "Deleted Ann vs Bo: Undo brings it back.".into();
    });
    cx.run_until_parked();
    view.update(cx, |v, _| assert_eq!(v.notice, "Deleted Ann vs Bo: Undo brings it back."));
}
