//! Notices, and closing or quitting with edits that can't be saved.
use super::*;

#[gpui_kit::test]
fn a_notice_of_edits_kept_apart_stays_until_a_page_has_shown_it(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (a, stem) = building(cx, &fixture, "Burn");
    let other = fixture.library.new_deck("Mixed", "Other").unwrap();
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
    let notice = super::super::startup_notices(&fixture.library).join(" ");
    assert!(notice.contains("couldn't be saved when Play Mode last closed"), "{notice}");
    assert!(notice.contains("\"Burn (unsaved edits)\""), "{notice}");
    super::super::notices_told(&fixture.library);
    assert!(super::super::startup_notices(&fixture.library).is_empty(), "said once");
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
    let notice = super::super::startup_notices(&fixture.library).join(" ");
    assert!(notice.contains("couldn't be kept in the Play library either"), "{notice}");
    let at = notice.split('"').find(|part| part.ends_with(".toml")).expect("the file, in quotes");
    let kept = DeckFile::parse(&fs::read_to_string(at).unwrap()).unwrap();
    assert_eq!((kept.name.as_str(), kept.count_of(Part::Main, "ALP:bear")), ("Burn (unsaved edits)", 1));
    // Once.
    super::super::notices_told(&fixture.library);
    assert!(super::super::startup_notices(&fixture.library).is_empty(), "said once");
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
