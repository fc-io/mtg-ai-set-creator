use super::*;
use crate::draft::{Draft, store};
use crate::game::Game;
use std::collections::BTreeMap;
use std::fs;
use tempfile::TempDir;

pub(super) fn write(root: &Path, rel: &str, bytes: impl AsRef<[u8]>) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

pub(super) fn read(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap()
}

/// A set with two cards and their art, a symbol, a template file and a
/// keyword, all committed.
pub(super) fn new_set() -> (TempDir, History) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "set.toml", "name = \"Test\"\ncode = \"TST\"\nsymbol = \"symbol.svg\"\n");
    write(root, "symbol.svg", "<svg>old</svg>");
    write(root, "card/bear.toml", "name = \"Bear\"\ntype_line = \"Creature — Bear\"\n");
    write(root, "card/wolf.toml", "name = \"Wolf\"\n");
    write(root, "card art/Bear.png", "old bear");
    write(root, "card art/Wolf.png", "old wolf");
    write(root, "template/template.toml", "# old\n");
    write(root, "keywords/flying.toml", "name = \"Flying\"\nreminder = \"Old reminder.\"\n");
    let history = History::open(root).unwrap();
    history.commit("Snapshot").unwrap().unwrap();
    (dir, history)
}

/// A set shared on GitHub: its own `.git`, its files committed.
#[cfg(unix)]
pub(super) fn shared_set() -> (TempDir, History) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "set.toml", "name = \"Test\"\n");
    write(root, "card/bear.toml", "name = \"Bear\"\n");
    write(root, "card art/Bear.png", "old bear");
    let git = |args: &[&str]| {
        let output = crate::git::command().current_dir(root).args(args).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    };
    git(&["init", "-q", "--initial-branch=main"]);
    git(&["config", "mtg.sync", "true"]);
    let history = History::open(root).unwrap();
    assert!(history.is_shared());
    history.commit("Snapshot").unwrap().unwrap();
    (dir, history)
}

/// Prunes the set's snapshots until the one at `snap` is gone, for ten
/// seconds at most: a process another test starts may hold a copy of this
/// one's lock files for a moment (until it runs its program; longer on a
/// loaded machine), and prune keeps a snapshot meanwhile, as it must while
/// one is in use.
pub(super) fn prune_until_gone(root: &Path, snap: &Path) {
    for _ in 0..500 {
        snapshot::prune(root, &[]);
        if !snap.exists() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Ends, when dropped, whether the test's assertions held or not, the
/// processes whose ids the files `pid_files` in `dir` hold by then, and
/// the process groups they lead: a test leaves nothing running on any
/// path. Never process or group 0, 1 or our own. Declared after the
/// folder, so it is dropped first.
#[cfg(unix)]
pub(super) struct Ends {
    pub(super) dir: PathBuf,
    pub(super) pid_files: &'static [&'static str],
}

#[cfg(unix)]
impl Drop for Ends {
    fn drop(&mut self) {
        let own = std::process::id() as libc::pid_t;
        for file in self.pid_files {
            let pid =
                fs::read_to_string(self.dir.join(file)).ok().and_then(|text| text.trim().parse::<libc::pid_t>().ok());
            if let Some(pid) = pid.filter(|&pid| pid > 1 && pid != own) {
                // SAFETY: kill(2) touches no memory of ours.
                unsafe {
                    libc::kill(-pid, libc::SIGKILL);
                    libc::kill(pid, libc::SIGKILL);
                }
            }
        }
    }
}

pub(super) fn cards(root: &Path, stems: &[&str]) -> BTreeMap<String, Card> {
    stems
        .iter()
        .map(|stem| (stem.to_string(), Card::from_toml(&read(root, &format!("card/{stem}.toml"))).unwrap()))
        .collect()
}

/// A booster draft of `stems`, pinned as the app deals one.
pub(super) fn deal(root: &Path, stems: &[&str]) -> Draft {
    let mut d = Draft { id: store::new_id(), local: true, ..Default::default() };
    d.deal.cards = cards(root, stems);
    d.deal.copies = (0..24).map(|i| stems[i % stems.len()].to_string()).collect();
    d.deal.packs = (0..24).map(|i| vec![i]).collect();
    d.deal.commit = pin(root, &d.deal.cards).commit();
    d
}

fn keyword(set: &SetMeta) -> String {
    set.keywords.iter().find(|k| k.name == "Flying").unwrap().reminder.clone()
}

fn symbol(set: &SetMeta) -> Option<&str> {
    set.extra.get("symbol").and_then(|v| v.as_str())
}

#[test]
fn a_deal_is_pinned_to_a_commit_holding_its_cards_and_art() {
    let (dir, history) = new_set();
    let root = dir.path();
    let d = deal(root, &["bear"]);
    let commit = d.deal.commit.clone().expect("pinned");
    assert_eq!(history.log(0, 1).unwrap()[0].entry.id, commit, "nothing changed: the newest commit");
    assert_eq!(history.file_at(&commit, "card/bear.toml").unwrap().unwrap(), read(root, "card/bear.toml").as_bytes());
    assert_eq!(history.file_at(&commit, "card art/Bear.png").unwrap().unwrap(), b"old bear");
    // It is kept in the draft file and read back.
    store::save(root, &d).unwrap();
    assert_eq!(store::read(root, &d.id).unwrap().deal.commit, Some(commit));
}

#[test]
fn uncommitted_edits_are_recorded_first_without_sweeping_in_unrelated_ones() {
    let (dir, history) = new_set();
    let root = dir.path();
    write(root, "card/bear.toml", "name = \"Bear\"\nrules_text = \"Trample\"\n");
    write(root, "card art/Bear.png", "new bear");
    write(root, "card/wolf.toml", "name = \"Wolf\"\nrules_text = \"Haste\"\n");
    write(root, "lore/world.md", "# World\n");
    let d = deal(root, &["bear"]);
    let commit = d.deal.commit.unwrap();
    let newest = &history.log(0, 1).unwrap()[0];
    assert_eq!(newest.entry.id, commit);
    assert_eq!(newest.entry.message, "Edit card art/Bear.png, card/bear.toml");
    let files: Vec<&str> = newest.files.iter().map(|(_, file)| file.as_str()).collect();
    assert_eq!(files, ["card art/Bear.png", "card/bear.toml"]);
    assert_eq!(history.file_at(&commit, "card art/Bear.png").unwrap().unwrap(), b"new bear");
    // The rest waits for the editor's next commit.
    assert_eq!(history.changed_files().unwrap(), ["card/wolf.toml", "lore/world.md"]);
}

#[test]
fn a_pinned_draft_keeps_its_art_template_symbol_and_keywords_while_the_set_changes() {
    let (dir, history) = new_set();
    let root = dir.path();
    let d = deal(root, &["bear"]);
    let mut frozen = Frozen::for_draft(root, &d);
    assert_eq!(frozen.root(), root, "nothing changed: the live set");
    assert_eq!(frozen.unpinned_reason(), None);
    assert!(!root.join(snapshot::DIR).exists(), "nothing written");

    write(root, "card art/Bear.png", "new bear");
    write(root, "template/template.toml", "# new\n");
    write(root, "symbol2.svg", "<svg>new</svg>");
    write(root, "set.toml", "name = \"Test\"\ncode = \"TST\"\nsymbol = \"symbol2.svg\"\n");
    write(root, "keywords/flying.toml", "name = \"Flying\"\nreminder = \"New reminder.\"\n");
    history.commit("Edit 5 files").unwrap().unwrap();
    let changed =
        ["card art/Bear.png", "template/template.toml", "set.toml", "keywords/flying.toml"].map(|f| root.join(f));
    assert!(frozen.refresh(changed.iter().map(PathBuf::as_path)));

    let snap = frozen.root().to_path_buf();
    assert_eq!(snap, root.join(snapshot::DIR).join(d.deal.commit.as_deref().unwrap()));
    assert_eq!(frozen.snapshot(), Some(snap.as_path()));
    assert_eq!(read(&snap, "card art/Bear.png"), "old bear");
    assert_eq!(read(&snap, "template/template.toml"), "# old\n");
    assert_eq!(read(&snap, "symbol.svg"), "<svg>old</svg>");
    assert_eq!(symbol(frozen.set()), Some("symbol.svg"));
    assert_eq!(keyword(frozen.set()), "Old reminder.");
    // Only what the cards use: not another card's art.
    assert!(!snap.join("card art/Wolf.png").exists());
    assert!(!snap.join("symbol2.svg").exists());

    let live = crate::project::load_set(root).unwrap();
    assert_eq!((symbol(&live), keyword(&live).as_str()), (Some("symbol2.svg"), "New reminder."));
    assert_eq!(read(root, "card art/Bear.png"), "new bear");
    // Opened again later, the same.
    let again = Frozen::for_draft(root, &d);
    assert_eq!(again.root(), snap);
    assert_eq!(keyword(again.set()), "Old reminder.");
}

#[test]
fn nothing_is_written_while_nothing_the_cards_draw_from_changed() {
    let (dir, history) = new_set();
    let root = dir.path();
    let d = deal(root, &["bear"]);
    let mut frozen = Frozen::for_draft(root, &d);
    // Edit Card during the draft: the card's text (frozen in the deal), a
    // new art version, another card and its art.
    write(root, "card/bear.toml", "name = \"Bear\"\nrules_text = \"Trample\"\nart = \"card art/Bear – 2.png\"\n");
    write(root, "card art/Bear – 2.png", "second bear");
    write(root, "card/wolf.toml", "name = \"Wolf\"\nrules_text = \"Haste\"\n");
    write(root, "card art/Wolf.png", "new wolf");
    let changed =
        ["card/bear.toml", "card art/Bear – 2.png", "card/wolf.toml", "card art/Wolf.png"].map(|f| root.join(f));
    frozen.refresh(changed.iter().map(PathBuf::as_path));
    assert_eq!(frozen.root(), root);
    history.commit("Edit 4 files").unwrap().unwrap();
    frozen.refresh(changed.iter().map(PathBuf::as_path));
    assert_eq!(frozen.root(), root);
    assert_eq!(Frozen::for_draft(root, &d).root(), root);
    assert!(!root.join(snapshot::DIR).exists());

    // A new image that the name matches first is noticed, though no file
    // the cards drew changed.
    write(root, "card art/Bear.jpg", "jpeg bear");
    assert!(frozen.refresh([root.join("card art/Bear.jpg").as_path()]));
    assert_ne!(frozen.root(), root);
    assert_eq!(read(frozen.root(), "card art/Bear.png"), "old bear");
    assert!(!frozen.root().join("card art/Bear.jpg").exists());
}

#[test]
fn a_snapshot_is_pruned_when_its_draft_is_gone() {
    let (dir, history) = new_set();
    let root = dir.path();
    let a = deal(root, &["bear"]);
    write(root, "card art/Bear.png", "middle bear");
    let b = deal(root, &["bear"]);
    assert_ne!(a.deal.commit, b.deal.commit);
    store::save(root, &a).unwrap();
    store::save(root, &b).unwrap();
    write(root, "card art/Bear.png", "new bear");
    history.commit("Edit card art/Bear.png").unwrap().unwrap();

    let first = Frozen::for_draft(root, &a);
    assert_eq!(read(first.root(), "card art/Bear.png"), "old bear");
    let snap = first.root().to_path_buf();
    drop(first);
    let first = snap;
    fs::remove_file(root.join(format!("drafts/{}.json", a.id))).unwrap();
    // Closed, and last used two hours ago.
    let two_hours_ago = |snap: &Path| {
        let then = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 60 * 60);
        fs::File::options().write(true).open(snap.join(".mtg/used")).unwrap().set_modified(then).unwrap();
    };
    two_hours_ago(&first);
    let second = Frozen::for_draft(root, &b);
    assert_eq!(read(second.root(), "card art/Bear.png"), "middle bear");
    prune_until_gone(root, &first);
    assert!(!first.exists(), "its draft is gone");
    assert!(second.root().exists());
    // Pruning keeps what a draft names, and what is in use.
    assert_eq!(snapshot::prune(root, &[]), 0);
    assert_eq!(snapshot::prune(root, &[b.deal.commit.as_deref().unwrap()]), 0);
    fs::remove_file(root.join(format!("drafts/{}.json", b.id))).unwrap();
    assert_eq!(snapshot::prune(root, &[b.deal.commit.as_deref().unwrap()]), 0);
    assert_eq!(snapshot::prune(root, &[]), 0, "open still");
    let snap = second.root().to_path_buf();
    drop(second);
    let second = snap;
    two_hours_ago(&second);
    prune_until_gone(root, &second);
    assert!(!second.exists());
}

#[test]
fn an_old_unpinned_draft_and_game_are_drawn_live_as_before() {
    let (dir, _history) = new_set();
    let root = dir.path();
    let mut d = deal(root, &["bear"]);
    d.deal.commit = None;
    let json = serde_json::to_string(&d).unwrap();
    assert!(!json.contains("\"commit\""), "an unpinned deal's file is as before");
    let game = Game { cards: d.deal.cards.clone(), ..Game::default() };
    let json = serde_json::to_string(&game).unwrap();
    assert!(!json.contains("commit"), "{json}");
    write(root, "card art/Bear.png", "new bear");
    write(root, "keywords/flying.toml", "name = \"Flying\"\nreminder = \"New reminder.\"\n");
    for frozen in [Frozen::for_draft(root, &d), Frozen::for_game(root, &game)] {
        assert_eq!(frozen.root(), root);
        assert_eq!(frozen.commit(), None);
        assert_eq!(keyword(frozen.set()), "New reminder.");
        assert!(frozen.unpinned_reason().is_some_and(|why| why.starts_with("Not pinned")));
    }
    assert!(!root.join(snapshot::DIR).exists());
}

#[test]
fn a_malformed_commit_id_is_refused() {
    let sha1 = "0123456789abcdef0123456789abcdef01234567";
    assert!(validate(sha1).is_ok());
    assert!(validate(&"a".repeat(64)).is_ok());
    for bad in ["", "abc", "HEAD", "--output=x", "../../etc/passwd", &sha1.to_uppercase(), &format!("{sha1}0")] {
        assert!(validate(bad).is_err(), "{bad}");
    }
    let (dir, _history) = new_set();
    let root = dir.path();
    let mut d = deal(root, &["bear"]);
    d.deal.commit = Some("--upload-pack=touch x".into());
    assert!(store::save(root, &d).is_err());
    let frozen = Frozen::for_draft(root, &d);
    assert_eq!(frozen.root(), root);
    assert!(frozen.unpinned_reason().unwrap().contains("isn't a valid commit id"));
    // A well-formed id this history lacks: another clone's, not synced.
    d.deal.commit = Some(sha1.into());
    let frozen = Frozen::for_draft(root, &d);
    assert_eq!(frozen.root(), root);
    assert!(frozen.unpinned_reason().unwrap().contains("isn't in this set's history"));
}

#[test]
fn a_set_without_history_deals_unpinned() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "set.toml", "name = \"Test\"\n");
    write(root, "card/bear.toml", "name = \"Bear\"\n");
    // `.mtg` can't be a folder here, so the history can't be made.
    write(root, ".mtg", "not a folder");
    let pin = pin(root, &cards(root, &["bear"]));
    assert!(matches!(&pin, Pin::Unpinned(why) if why.contains("history")), "{pin:?}");
    assert_eq!(pin.commit(), None);
    // Reading a pin never makes a history.
    let other = tempfile::tempdir().unwrap();
    write(other.path(), "set.toml", "name = \"Test\"\n");
    let frozen = Frozen::for_cards(other.path(), Some(&"b".repeat(40)), []);
    assert!(frozen.unpinned_reason().unwrap().contains("no history"));
    assert!(!other.path().join(".mtg").exists());
}

#[test]
fn games_are_pinned_to_their_set_and_constructed_ones_to_each_set() {
    let (dir, _history) = new_set();
    let root = dir.path();
    // A limited game: its cards and a basic land from outside the set.
    let mut game = Game { cards: cards(root, &["bear"]), ..Game::default() };
    let (stem, plains) = crate::game::setup::basic(0);
    game.cards.insert(stem, plains);
    game.commit = pin(root, &game.cards).commit();
    assert!(game.commit.is_some());
    write(root, "card art/Bear.png", "new bear");
    let frozen = Frozen::for_game(root, &game);
    assert_eq!(read(frozen.root(), "card art/Bear.png"), "old bear");

    // A constructed game names the set by code.
    let (other, _) = new_set();
    let text = format!("[[set]]\ncode = \"SWE\"\npath = '{}'\nconstructed = true\n", other.path().display()); // slash-ok: a real path
    let (sets, problems) = crate::play::Sets::parse(&text);
    assert!(problems.is_empty(), "{problems:?}");
    let mut constructed = Game::default();
    for (stem, card) in cards(other.path(), &["wolf"]) {
        constructed.cards.insert(format!("~set/SWE/{stem}"), card);
    }
    pin_constructed(&mut constructed, &sets);
    assert_eq!(constructed.set_commits.keys().collect::<Vec<_>>(), ["SWE"]);
    write(other.path(), "card art/Wolf.png", "new wolf");
    let frozen = Frozen::for_constructed(other.path(), "SWE", &constructed);
    assert_eq!(read(frozen.root(), "card art/Wolf.png"), "old wolf");
    assert!(!frozen.root().join("card art/Bear.png").exists());
}

#[test]
fn a_pin_that_takes_too_long_deals_unpinned() {
    let (dir, _history) = new_set();
    let root = dir.path();
    write(root, "card art/Bear.png", "new bear");
    let pin = pin_within(root, &cards(root, &["bear"]), std::time::Duration::ZERO);
    assert!(matches!(&pin, Pin::Unpinned(why) if why.ends_with("took too long.")), "{pin:?}");
    let pin = pin_within(root, &cards(root, &["bear"]), PIN_WAIT);
    assert!(pin.commit().is_some(), "{pin:?}");
}

#[test]
fn a_meld_back_keeps_the_art_its_partner_card_names() {
    let (dir, history) = new_set();
    let root = dir.path();
    write(
        root,
        "card/gisela.toml",
        "name = \"Gisela\"\nlayout = \"meld\"\nmeld_with = \"Bruna\"\n\n[[faces]]\nname = \"Brisela\"\nart = \"card art/melded/big.png\"\n",
    );
    write(
        root,
        "card/bruna.toml",
        "name = \"Bruna\"\nlayout = \"meld\"\nmeld_with = \"Gisela\"\nmelds_into = \"Brisela\"\n",
    );
    write(root, "card art/melded/big.png", "old big");
    history.commit("Add the meld pair").unwrap().unwrap();
    // Only Bruna is dealt: its back is Gisela's second face.
    let d = deal(root, &["bruna"]);
    write(root, "card art/melded/big.png", "new big");
    history.commit("Edit card art/melded/big.png").unwrap().unwrap();
    let frozen = Frozen::for_draft(root, &d);
    assert_ne!(frozen.root(), root);
    assert_eq!(read(frozen.root(), "card art/melded/big.png"), "old big");
    assert_eq!(read(frozen.root(), "card/gisela.toml"), read(root, "card/gisela.toml"), "the partner's file too");
}

#[test]
fn a_sets_cards_are_read_as_a_commit_had_them() {
    let (dir, history) = new_set();
    let root = dir.path();
    write(root, "card/tokens/goblin.toml", "name = \"Goblin\"\ntype_line = \"Token Creature — Goblin\"\n");
    write(root, "card/.hidden.toml", "name = \"Hidden\"\n");
    let commit = history.commit("Add a goblin").unwrap().unwrap();
    write(
        root,
        "card/tokens/goblin.toml",
        "name = \"Goblin\"\ntype_line = \"Token Creature — Goblin\"\nrules_text = \"Haste\"\n",
    );
    write(root, "card/new.toml", "name = \"New\"\n");
    history.commit("Edit 2 files").unwrap().unwrap();
    let then = set_cards_at(root, &commit).unwrap();
    assert_eq!(then.keys().collect::<Vec<_>>(), ["bear", "goblin", "wolf"]);
    assert_eq!(then["goblin"].rules_text, None);
    let now = crate::game::setup::set(root);
    assert_eq!(now["goblin"].rules_text.as_deref(), Some("Haste"));
    assert!(set_cards_at(root, "HEAD").is_err());
    assert!(set_cards_at(root, &"c".repeat(40)).is_err());
}
