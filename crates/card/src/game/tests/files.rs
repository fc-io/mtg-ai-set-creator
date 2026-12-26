//! `games/<id>.json` from another clone, as `draft/store/tests.rs` treats drafts.
use super::*;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::path::Path;

const MAX_BYTES: u64 = 16 * 1024 * 1024;

fn path(root: &Path, g: &Game) -> std::path::PathBuf {
    root.join(format!("{}/{}.json", store::DIR, g.id))
}

fn record(g: &Game) -> Value {
    json!({"version": 1, "game": g})
}

#[test]
fn newer_formats_and_unknown_actions_fail_closed() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let g = game();
    store::save(dir.path(), &g)?;
    let file = path(dir.path(), &g);
    let good = fs::read(&file)?;
    let mut newer = record(&g);
    newer["version"] = 2.into();
    let mut action = record(&g);
    action["game"]["log"][0]["action"] = json!({"do": "teleport"});
    let mut zone = record(&g);
    zone["game"]["log"].as_array_mut().unwrap().push(json!({
        "seat": 0, "source": "Human", "at": 0,
        "action": {"do": "move", "ids": [0], "to": "sideboard"}
    }));
    let mut extra = record(&g);
    extra["extra"] = true.into();
    for bad in [newer, action, zone, extra] {
        let bytes = serde_json::to_vec(&bad)?;
        fs::write(&file, &bytes)?;
        assert!(store::read(dir.path(), &g.id).is_err(), "{bad}");
        assert!(store::save(dir.path(), &g).is_err(), "a save replaced a file it can't read");
        assert_eq!(fs::read(&file)?, bytes);
    }
    fs::write(&file, &good)?;
    assert_eq!(store::read(dir.path(), &g.id)?, g);
    Ok(())
}

/// Where a newer build put a field of its own: the game, a player, an
/// entry, a review and the origin.
const NEWER: [&str; 5] = ["/game", "/game/players/1", "/game/log/2", "/game/reviews/0", "/game/origin"];

fn unknown<'a>(g: &'a mut Game, at: &str) -> &'a mut Extra {
    match at {
        "/game" => &mut g.extra,
        "/game/players/1" => &mut g.players[1].extra,
        "/game/log/2" => &mut g.log[2].extra,
        "/game/reviews/0" => &mut g.reviews[0].extra,
        _ => &mut g.origin.as_mut().unwrap().extra,
    }
}

#[test]
fn fields_a_newer_version_added_survive_a_save_by_this_one() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut g = game();
    g.origin = Some(Origin { draft: "night".into(), seats: [0, 3], ..Origin::default() });
    g.reviews.push(Review { source: Source::Local, at: 2, text: "Close game.".into(), ..Review::default() });
    store::save(root, &g)?;
    let plain = fs::read(path(root, &g))?;
    let future = json!({"list": [1, {"text": "é", "none": null}], "ratio": 1.5, "on": true});
    let mut newer: Value = serde_json::from_slice(&plain)?;
    for at in NEWER {
        newer.pointer_mut(at).unwrap()["future"] = future.clone();
    }
    fs::write(path(root, &g), serde_json::to_vec_pretty(&newer)?)?;
    // This build reads it, plays on and saves: the fields are still there.
    let mut g = store::read(root, &g.id)?;
    g.act(0, Source::Human, Action::Draw { count: 1 }, 3)?;
    store::save(root, &g)?;
    let bytes = fs::read(path(root, &g))?;
    let saved: Value = serde_json::from_slice(&bytes)?;
    for at in NEWER {
        let kept = serde_json::to_string(&saved.pointer(at).unwrap()["future"])?;
        assert_eq!(kept, serde_json::to_string(&future)?, "{at}");
    }
    // The rest is what this build writes, and saving again changes nothing.
    let mut known = saved.clone();
    for at in NEWER {
        known.pointer_mut(at).unwrap().as_object_mut().unwrap().remove("future");
    }
    known["game"]["log"].as_array_mut().unwrap().pop();
    assert_eq!(known, serde_json::from_slice::<Value>(&plain)?);
    store::save(root, &store::read(root, &g.id)?)?;
    assert_eq!(fs::read(path(root, &g))?, bytes);
    // A window that never read them can't save over them.
    for at in NEWER {
        let mut stale = g.clone();
        unknown(&mut stale, at).clear();
        assert!(store::save(root, &stale).is_err(), "a save dropped {at}'s new field");
        let mut changed = g.clone();
        unknown(&mut changed, at).insert("future".into(), json!(2));
        assert!(store::save(root, &changed).is_err(), "a save changed {at}'s new field");
    }
    assert_eq!(fs::read(path(root, &g))?, bytes);
    // They are bounded like any other text from another clone.
    for at in NEWER {
        let mut huge = newer.clone();
        huge.pointer_mut(at).unwrap()["future"] = json!("x".repeat(10_000));
        fs::write(path(root, &g), serde_json::to_vec(&huge)?)?;
        assert!(store::read(root, &g.id).is_err(), "{at}");
    }
    Ok(())
}

#[test]
fn new_ids_sort_newest_first_and_unfinished_writes_are_not_games() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    assert!(store::load(root)?.is_empty());
    let first = game();
    let last = game();
    assert!(first.id < last.id);
    store::save(root, &last)?;
    store::save(root, &first)?;
    fs::write(root.join("games/.abandoned.partial"), "{")?;
    assert_eq!(store::load(root)?, [last, first]);
    Ok(())
}

#[test]
fn hostile_or_broken_games_are_neither_skipped_nor_overwritten() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut g = game();
    g.act(0, Source::Human, Action::Draw { count: 1 }, 0)?;
    store::save(root, &g)?;
    let file = path(root, &g);
    let mut wrong_id = g.clone();
    wrong_id.id = store::new_id();
    let mut impossible = g.clone();
    impossible.log.push(Entry::new(1, Source::Human, Action::Draw { count: 99 }, 0));
    // Never possible, taken back since: still never recorded.
    let mut dead = g.clone();
    let at = dead.log.len();
    dead.log.push(Entry::new(1, Source::Human, Action::Tap { ids: vec![usize::MAX] }, 0));
    dead.log.push(Entry::new(1, Source::Human, Action::TakeBack { to: at }, 0));
    let mut art = g.clone();
    art.cards.get_mut("card/bear").unwrap().art = Some("../private.png".into());
    let mut face_art = g.clone();
    let bear = face_art.cards.get_mut("card/bear").unwrap();
    bear.faces =
        vec![crate::faces::Face { name: "Back".into(), art: Some("/etc/passwd".into()), ..Default::default() }];
    let mut stem = g.clone();
    stem.cards.insert("C:/Windows/win.ini".into(), Card::named("Leak"));
    let mut long = g.clone();
    long.cards.insert(format!("card/{}", "x".repeat(500)), Card::named("Long"));
    let mut token = g.clone();
    let leak = Card { art: Some("../../../.ssh/id_rsa".into()), ..Card::named("Goblin") };
    token.log.push(Entry::new(0, Source::Human, Action::Token { stem: None, card: Some(Box::new(leak)), count: 1 }, 0));
    let mut origin = g.clone();
    origin.origin = Some(Origin { draft: "d".into(), seats: [0, 99], ..Origin::default() });
    let mut corrupt = g.clone();
    corrupt.first = 5;
    for bad in [&wrong_id, &impossible, &dead, &art, &face_art, &stem, &long, &token, &origin, &corrupt] {
        if bad.id == g.id {
            assert!(store::save(root, bad).is_err(), "saved {:?}", bad.log.last());
        }
        let bytes = serde_json::to_vec(&record(bad))?;
        fs::write(&file, &bytes)?;
        assert!(store::read(root, &g.id).is_err());
        assert!(store::load(root).is_err());
        assert!(store::save(root, &g).is_err());
        assert_eq!(fs::read(&file)?, bytes);
    }
    fs::write(&file, b"{")?;
    assert!(store::read(root, &g.id).is_err() && store::save(root, &g).is_err());
    File::create(&file)?.set_len(MAX_BYTES + 1)?;
    assert!(store::read(root, &g.id).is_err());
    assert!(store::save(root, &g).is_err());
    Ok(())
}

#[test]
fn the_log_and_reviews_on_disk_only_grow() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut g = game();
    g.origin = Some(Origin { draft: "night".into(), seats: [0, 3], ..Origin::default() });
    store::save(root, &g)?;
    g.act(0, Source::Human, Action::Draw { count: 1 }, 1)?;
    g.reviews.push(Review { source: Source::Local, at: 2, text: "Close game.".into(), ..Review::default() });
    store::save(root, &g)?;
    let mut stale = g.clone();
    stale.log.pop();
    let mut rewritten = g.clone();
    rewritten.log.last_mut().unwrap().at = 9;
    let mut unreviewed = g.clone();
    unreviewed.reviews.clear();
    let mut rekeyed = g.clone();
    rekeyed.keywords.insert("flying".into(), "Can't be blocked except by flyers.".into());
    let mut moved = g.clone();
    moved.origin = None;
    let mut reseeded = g.clone();
    reseeded.seed += 1;
    for other in [stale, rewritten, unreviewed, rekeyed, moved, reseeded] {
        assert!(store::save(root, &other).is_err(), "a save rewrote another window's game");
    }
    assert_eq!(store::read(root, &g.id)?, g);
    g.act(1, Source::Human, Action::Say { text: "Nice".into() }, 3)?;
    g.reviews.push(Review { source: Source::Human, at: 4, text: "Good deck.".into(), ..Review::default() });
    store::save(root, &g)?;
    store::save(root, &g)?;
    assert_eq!(store::read(root, &g.id)?, g);
    Ok(())
}

#[test]
fn closing_and_reopening_a_game_is_the_one_other_change_a_save_may_make() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut g = game();
    g.act(0, Source::Human, Action::Draw { count: 1 }, 1)?;
    store::save(root, &g)?;
    let open = fs::read(path(root, &g))?;
    assert!(!String::from_utf8_lossy(&open).contains("closed"), "an open game's file doesn't mention it");
    g.close()?;
    store::save(root, &g)?;
    let closed = store::read(root, &g.id)?;
    assert!(closed.closed && closed == g);
    assert_eq!(serde_json::from_slice::<Value>(&fs::read(path(root, &g))?)?["game"]["closed"], true);
    // Closed or not, the rest stays append-only.
    let mut stale = g.clone();
    stale.log.pop();
    let mut reviewed = g.clone();
    reviewed.reviews.push(Review { source: Source::Human, at: 2, text: "Stopped early.".into(), ..Review::default() });
    assert!(store::save(root, &stale).is_err());
    store::save(root, &reviewed)?;
    // Another window that never saw it closed reopens it; and back.
    let mut other = reviewed.clone();
    other.reopen()?;
    store::save(root, &other)?;
    assert!(!store::read(root, &g.id)?.closed);
    store::save(root, &reviewed)?;
    // Reopened, it plays on and saves.
    let mut g = store::read(root, &g.id)?;
    g.reopen()?;
    g.act(1, Source::Human, Action::Concede, 3)?;
    store::save(root, &g)?;
    assert_eq!(store::read(root, &g.id)?, g);
    assert!(!g.closed && g.clone().close().is_err(), "a concession ended it");
    // A file that claims a concession and closed is refused.
    let mut both = record(&g);
    both["game"]["closed"] = true.into();
    let bytes = serde_json::to_vec(&both)?;
    fs::write(path(root, &g), &bytes)?;
    assert!(store::read(root, &g.id).is_err() && store::load(root).is_err());
    assert!(store::save(root, &g).is_err(), "a save replaced a file it can't read");
    assert_eq!(fs::read(path(root, &g))?, bytes);
    Ok(())
}

#[test]
fn ids_cannot_name_another_path_or_device() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut g = game();
    for id in ["", ".", "../escape", "a/b", "a\\b", "C:asset", "nul", "COM1", "lpt9", "a.json", &"x".repeat(97)] {
        g.id = id.to_string();
        assert!(store::save(dir.path(), &g).is_err(), "{id}");
        assert!(store::read(dir.path(), id).is_err(), "{id}");
    }
    assert!(!dir.path().join(store::DIR).exists());
    Ok(())
}

#[cfg(unix)]
#[test]
fn rejects_linked_files_and_directories() -> Result<()> {
    use std::os::unix::fs::symlink;
    let set = tempfile::tempdir()?;
    let other = tempfile::tempdir()?;
    let mut g = game();
    store::save(other.path(), &g)?;
    let linked = set.path().join(store::DIR);
    let real = other.path().join(store::DIR);
    let name = format!("{}.json", g.id);
    g.act(0, Source::Human, Action::Pass, 0)?;
    symlink(&real, &linked)?;
    assert!(store::load(set.path()).is_err());
    assert!(store::save(set.path(), &g).is_err());
    fs::remove_file(&linked)?;
    fs::create_dir(&linked)?;
    symlink(real.join(&name), linked.join(&name))?;
    assert!(store::read(set.path(), &g.id).is_err());
    assert!(store::load(set.path()).is_err());
    assert!(store::save(set.path(), &g).is_err());
    assert_eq!(store::read(other.path(), &g.id)?.log.len(), g.log.len() - 1, "the linked game was written");
    Ok(())
}

/// A game saved before whose file is gone (deleted in another window, by a
/// sync) isn't written again by a later save of it: the save says Gone.
/// A new game's first save makes its file as ever.
#[test]
fn a_saved_game_whose_file_is_gone_is_never_written_again() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let g = game();
    store::save(dir.path(), &g)?;
    store::save_existing(dir.path(), &g)?;
    fs::remove_file(path(dir.path(), &g))?;
    let err = store::save_existing(dir.path(), &g).unwrap_err();
    assert!(err.downcast_ref::<store::Gone>().is_some(), "{err:#}");
    assert!(!path(dir.path(), &g).exists(), "not written again");
    store::save(dir.path(), &g)?;
    assert!(path(dir.path(), &g).exists(), "a new game's save makes its file");
    Ok(())
}

/// A game saved before whose whole `games/` folder is gone: refused as
/// Gone, and no empty folder made in its place.
#[test]
fn a_saved_game_whose_folder_is_gone_makes_no_folder() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let g = game();
    store::save(dir.path(), &g)?;
    fs::remove_dir_all(dir.path().join(store::DIR))?;
    let err = store::save_existing(dir.path(), &g).unwrap_err();
    assert!(err.downcast_ref::<store::Gone>().is_some(), "{err:#}");
    assert!(!dir.path().join(store::DIR).exists(), "no folder made");
    Ok(())
}

/// Only a game file not found is gone: a link where it was, or a failure to
/// look at it (here a `games` that is a file, so the look fails with "not
/// a directory"), is an error of the save, never a deleted game. The look
/// right before the rename took any such error for a deletion.
#[cfg(unix)]
#[test]
fn only_a_game_file_not_found_is_gone() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let g = game();
    store::save(dir.path(), &g)?;
    let file = path(dir.path(), &g);
    assert!(!store::is_gone(&file)?, "there");
    let link = dir.path().join("link.json");
    std::os::unix::fs::symlink(&file, &link)?;
    assert!(store::is_gone(&link).is_err(), "a link is an error");
    let flat = tempfile::tempdir()?;
    fs::write(flat.path().join(store::DIR), "a file")?;
    let under = flat.path().join(store::DIR).join(format!("{}.json", g.id));
    assert!(store::is_gone(&under).is_err(), "not a directory is an error");
    // The save's first looks say the same: an error, not Gone.
    let err = store::save_existing(flat.path(), &g).unwrap_err();
    assert!(err.downcast_ref::<store::Gone>().is_none(), "{err:#}");
    fs::remove_file(&file)?;
    assert!(store::is_gone(&file)?, "not found is gone");
    Ok(())
}
