use super::*;
use crate::draft::{Build, Deal, SEATS, Source, ranking};
use crate::{Card, git, history::History};

fn table() -> Draft {
    let mut deal = Deal::default();
    for key in ["a", "b"] {
        deal.cards.insert(key.into(), Card::named(key));
    }
    for i in 0..3 * SEATS {
        deal.packs.push(vec![2 * i, 2 * i + 1]);
        deal.copies.extend(["a".to_string(), "b".to_string()]);
    }
    Draft { id: new_id(), model: "test-v1".into(), deal, ..Draft::default() }
}

fn choose(d: &mut Draft, seat: usize) {
    let turn = d.turn(seat).unwrap();
    let chosen = turn.offered[0];
    let source = if seat == 0 { Source::Human } else { Source::Llm(d.model.clone()) };
    d.lock(seat, turn, chosen, source, "Cheap threat".into(), "Draft tempo".into()).unwrap();
}

#[test]
fn legacy_deals_resume_as_booster_and_unknown_formats_fail_closed() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut d = table();
    choose(&mut d, 0);
    save(dir.path(), &d)?;
    let path = dir.path().join(format!("drafts/{}.json", d.id));
    let mut old = serde_json::to_value(Record { version: VERSION, draft: &d })?;
    for key in ["format", "arena_ranked", "arena_filter", "translations_frozen"] {
        old["draft"]["deal"].as_object_mut().unwrap().remove(key);
    }
    fs::write(&path, serde_json::to_vec(&old)?)?;
    let restored = read(dir.path(), &d.id)?;
    assert_eq!(restored, d);
    assert_eq!(restored.deal.format, crate::draft::Format::Booster);
    assert_eq!(restored.deal.picks_per_seat(), 6);
    choose(&mut d, 1);
    save(dir.path(), &d)?;
    old["draft"]["deal"]["format"] = "Future".into();
    fs::write(&path, serde_json::to_vec(&old)?)?;
    assert!(read(dir.path(), &d.id).is_err());
    Ok(())
}

#[test]
fn shared_set_history_records_partial_picks_and_every_final_build() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    for args in [["init", "-q", "--initial-branch=main"], ["config", "mtg.sync", "true"]] {
        let output =
            git::command().env_remove("GIT_DIR").env_remove("GIT_WORK_TREE").current_dir(root).args(args).output()?;
        git::check(output, args[0])?;
    }
    fs::write(root.join("set.toml"), "name = \"Test\"\n")?;
    let history = History::open(root)?;
    assert!(history.is_shared());
    history.commit("Create set")?;
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let deal = crate::draft::supply::deal(&sample, "draft-night", true, None, 0)?;
    let mut d = Draft { deal, id: new_id(), model: "test-v1".into(), ..Draft::default() };
    let file = format!("drafts/{}.json", d.id);
    choose(&mut d, 0);
    choose(&mut d, 1);
    d.working.main = vec![0];
    d.watched.push(1);
    save(root, &d)?;
    assert_eq!(history.changed_files()?, std::slice::from_ref(&file));
    assert!(!root.join(".mtg/drafts").exists());
    let first = history.commit("Draft the first two cards")?.unwrap();
    let partial = d.clone();
    d = read(root, &d.id)?;
    assert_eq!(partial, d);
    while !d.complete() {
        let seat = d.picks.len() % SEATS;
        choose(&mut d, seat);
    }
    assert_eq!(d.picks.len(), 360);
    assert_eq!(d.picks.iter().filter(|p| p.offered.len() == 1).count(), 24);
    for seat in [0, 0, 1] {
        d.builds.push(Build {
            seat,
            source: if seat == 0 { Source::Human } else { Source::Llm(d.model.clone()) },
            main: vec![d.pool(seat)[d.builds.len()]],
            basics: [0, 39, 0, 0, 0],
            side_basics: [0; 5],
            assessment: format!("Playable build {}", d.builds.len()),
            strategy_review: "Tempo was open".into(),
        });
    }
    d.revealed = true;
    save(root, &d)?;
    assert!(save(root, &partial).is_err(), "a stale tab cannot erase decisions");
    let last = history.commit("Finish the table")?.unwrap();
    assert_eq!(history.file_count(&file)?, 2);
    for (commit, expected) in [(first, &partial), (last, &d)] {
        let bytes = history.file_at(&commit, &file)?.unwrap();
        let record: Record<Draft> = serde_json::from_slice(&bytes)?;
        assert_eq!(record.version, VERSION);
        assert_eq!(&record.draft, expected);
    }
    let loaded = load(root)?;
    assert_eq!(
        ranking::rank(&loaded, ranking::Filter::Both),
        ranking::rank(std::slice::from_ref(&d), ranking::Filter::Both)
    );
    assert_eq!(loaded, [d]);
    Ok(())
}

#[test]
fn new_ids_sort_newest_first_and_unfinished_writes_are_not_drafts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    assert!(load(root)?.is_empty());
    let first = table();
    let last = table();
    assert!(first.id < last.id);
    save(root, &last)?;
    save(root, &first)?;
    fs::write(root.join("drafts/.abandoned.partial"), "{")?;
    assert_eq!(load(root)?, [last, first]);
    Ok(())
}

#[test]
fn malformed_or_newer_history_is_neither_skipped_nor_overwritten() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut d = table();
    choose(&mut d, 1);
    save(root, &d)?;
    let path = root.join(format!("drafts/{}.json", d.id));
    let mut wrong_id = d.clone();
    wrong_id.id = new_id();
    let mut corrupt = d.clone();
    corrupt.picks[0].chosen = usize::MAX;
    let mut outside = d.clone();
    outside.deal.cards.get_mut("a").unwrap().art = Some("../private.png".into());
    assert!(save(root, &corrupt).is_err());
    assert_eq!(read(root, &d.id)?, d);
    for bytes in [
        b"{".to_vec(),
        serde_json::to_vec(&Record { version: VERSION + 1, draft: &d })?,
        serde_json::to_vec(&Record { version: VERSION, draft: &wrong_id })?,
        serde_json::to_vec(&Record { version: VERSION, draft: &corrupt })?,
        serde_json::to_vec(&Record { version: VERSION, draft: &outside })?,
    ] {
        fs::write(&path, &bytes)?;
        assert!(read(root, &d.id).is_err());
        assert!(load(root).is_err());
        assert!(save(root, &d).is_err());
        assert_eq!(fs::read(&path)?, bytes);
    }
    File::create(&path)?.set_len(MAX_BYTES + 1)?;
    assert!(read(root, &d.id).is_err());
    Ok(())
}

#[test]
fn ids_cannot_name_another_path_or_device() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut d = table();
    for id in ["", ".", "../escape", "a/b", "a\\b", "C:asset", "nul", "COM1", "a.json"] {
        d.id = id.to_string();
        assert!(save(dir.path(), &d).is_err(), "{id}");
        assert!(read(dir.path(), id).is_err(), "{id}");
    }
    assert!(!dir.path().join("drafts").exists());
    Ok(())
}

#[cfg(unix)]
#[test]
fn rejects_linked_files_and_directories() -> Result<()> {
    use std::os::unix::fs::symlink;
    let set = tempfile::tempdir()?;
    let other = tempfile::tempdir()?;
    let mut d = table();
    save(other.path(), &d)?;
    let linked = set.path().join("drafts");
    let real = other.path().join("drafts");
    let name = format!("{}.json", d.id);
    d.excluded = true;
    symlink(&real, &linked)?;
    assert!(load(set.path()).is_err());
    assert!(save(set.path(), &d).is_err());
    fs::remove_file(&linked)?;
    fs::create_dir(&linked)?;
    symlink(real.join(&name), linked.join(name))?;
    assert!(read(set.path(), &d.id).is_err());
    assert!(save(set.path(), &d).is_err());
    assert!(!read(other.path(), &d.id)?.excluded);
    Ok(())
}

#[test]
fn a_draft_keeps_its_chosen_model_and_one_without_reads_as_before() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut d = Draft { model_key: Some("codex:gpt-test".into()), ..table() };
    save(dir.path(), &d)?;
    let path = dir.path().join(format!("drafts/{}.json", d.id));
    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(saved["draft"]["model_key"], "codex:gpt-test");
    assert_eq!(read(dir.path(), &d.id)?.model_key.as_deref(), Some("codex:gpt-test"));
    // A draft saved before the field: no key, and none written back.
    d.model_key = None;
    save(dir.path(), &d)?;
    assert!(!fs::read_to_string(&path)?.contains("model_key"));
    assert_eq!(read(dir.path(), &d.id)?, d);
    Ok(())
}

#[test]
fn closing_a_draft_saves_over_its_file_and_an_old_file_reads_as_open() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut d = table();
    choose(&mut d, 0);
    save(dir.path(), &d)?;
    let path = dir.path().join(format!("drafts/{}.json", d.id));
    // Written before the flag: no `closed`, and open.
    assert!(!fs::read_to_string(&path)?.contains("closed"));
    assert!(!read(dir.path(), &d.id)?.closed);
    // The guard compares the deal, picks and builds: the flag saves.
    d.closed = true;
    save(dir.path(), &d)?;
    assert!(read(dir.path(), &d.id)?.closed);
    d.closed = false;
    save(dir.path(), &d)?;
    assert_eq!(read(dir.path(), &d.id)?, d);
    assert!(!fs::read_to_string(&path)?.contains("closed"));
    Ok(())
}

#[test]
fn fields_a_newer_version_wrote_are_kept_when_this_one_saves() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut d = table();
    save(dir.path(), &d)?;
    let path = dir.path().join(format!("drafts/{}.json", d.id));
    let mut file: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    file["draft"]["future_draft"] = serde_json::json!({ "seats": [1, 2] });
    file["draft"]["deal"]["future_deal"] = serde_json::json!("kept");
    fs::write(&path, serde_json::to_vec_pretty(&file)?)?;
    // This version picks and saves.
    d = read(dir.path(), &d.id)?;
    choose(&mut d, 0);
    save(dir.path(), &d)?;
    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(saved["draft"]["future_draft"], serde_json::json!({ "seats": [1, 2] }));
    assert_eq!(saved["draft"]["deal"]["future_deal"], "kept");
    assert_eq!(read(dir.path(), &d.id)?, d);
    Ok(())
}
