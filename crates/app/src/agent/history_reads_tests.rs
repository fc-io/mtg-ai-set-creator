//! What a message reads from the set's history, pinned on a history with
//! more versions than are read, a card deleted and made again, a file
//! name with a space and an accent in a subfolder, an edit not yet
//! committed and (in a shared set) a merge: who wrote each field
//! ([`super::memory::authorship`]), the earlier versions
//! ([`super::card_history`]) and the rejected changes
//! ([`super::memory::rejected`]), whichever way they're read from git.

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use card::Card;
use card::attribution::AgentMark;
use card::history::History;

use super::AgentContext;
use super::refs::{Attachment, Body};

const HOUND: &str = "card/ember_hound.toml";
const ASH: &str = "card/red/ash hound é.toml";
const BUSY: &str = "card/busy.toml";
const GALE: &str = "card/gale.toml";
const DRAKE: &str = "card/wind_drake.toml";

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn card(name: &str, rules: &str, flavor: &str, power: &str) -> String {
    format!(
        "name = \"{name}\"\nmana_cost = \"{{1}}{{R}}\"\ntype_line = \"Creature — Dog\"\nrarity = \"common\"\nrules_text = \"{rules}\"\nflavor_text = \"{flavor}\"\npower = \"{power}\"\ntoughness = \"2\"\n"
    )
}

fn agent(prompt: &str) -> AgentMark {
    AgentMark::new("codex", "gpt-test", "Fredrik <f@example.invalid>").with_prompt(prompt)
}

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(["-c", "user.name=Fredrik", "-c", "user.email=f@example.invalid", "-c", "commit.gpgSign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// The set: Ember Hound (the user's, then the agent's haste), Ash Hound
/// (made, rewritten by the agent, deleted, made again by the agent, its
/// power the user's), Busy (the agent's flavor, then more of the user's
/// rules versions than are read), Gale (the agent's, with the user's
/// flavor not committed yet) and Wind Drake (the user's alone). `shared`:
/// in the set's own `.git` (a set shared on GitHub), with a branch merged
/// into it.
fn rich_set(shared: bool) -> (tempfile::TempDir, History) {
    let dir = tempfile::tempdir().unwrap();
    let root = card::platform::canonical_or_same(dir.path());
    write(&root, "set.toml", "name = \"Test\"\n");
    if shared {
        git(&root, &["init", "-q", "--initial-branch=main"]);
        git(&root, &["config", "mtg.sync", "true"]);
    }
    write(&root, HOUND, &card("Ember Hound", "Trample", "It smells the coast.", "2"));
    write(&root, ASH, &card("Ash Hound", "Menace", "Soot.", "2"));
    write(&root, BUSY, &card("Busy", "R0", "Plain.", "1"));
    write(&root, DRAKE, &card("Wind Drake", "Flying", "Wind.", "2"));
    let history = History::open(&root).unwrap();
    history.commit("Snapshot on opening").unwrap();
    let by_agent = |file: &str, prompt: &str| {
        history.commit_as(&format!("Agent: updated {file}"), Some(&agent(prompt))).unwrap();
    };
    write(&root, HOUND, &card("Ember Hound", "Haste", "It smells the coast.", "2"));
    by_agent(HOUND, "Give the red commons haste");
    write(&root, ASH, &card("Ash Hound", "Menace", "Soot and cinders.", "2"));
    by_agent(ASH, "Better flavor");
    std::fs::remove_file(root.join(ASH)).unwrap();
    history.commit(&format!("Archive {ASH}")).unwrap();
    write(&root, ASH, &card("Ash Hound", "Deathtouch", "Back from the ash.", "3"));
    history.commit_as(&format!("Agent: created {ASH}"), Some(&agent("Bring back the hound"))).unwrap();
    write(&root, ASH, &card("Ash Hound", "Deathtouch", "Back from the ash.", "4"));
    history.commit(&format!("Edit {ASH}")).unwrap();
    write(&root, BUSY, &card("Busy", "R0", "Agent's.", "1"));
    by_agent(BUSY, "Flavor for Busy");
    for step in 1..=22 {
        write(&root, BUSY, &card("Busy", &format!("R{step}"), "Agent's.", "1"));
        history.commit(&format!("Edit {BUSY}")).unwrap();
    }
    write(&root, GALE, &card("Gale", "Flying", "Agent's gale.", "1"));
    history.commit_as(&format!("Agent: created {GALE}"), Some(&agent("A blue flier"))).unwrap();
    if shared {
        // A side branch from before Gale changes the hound's flavor; merged.
        git(&root, &["branch", "side", "HEAD~3"]);
        git(&root, &["checkout", "-q", "side"]);
        write(&root, HOUND, &card("Ember Hound", "Haste", "From the side.", "2"));
        git(&root, &["commit", "-q", "-am", "Edit card/ember_hound.toml on the side"]);
        git(&root, &["checkout", "-q", "main"]);
        git(&root, &["merge", "-q", "--no-ff", "-m", "Merge side", "side"]);
    }
    write(&root, GALE, &card("Gale", "Flying", "The user's gale.", "1"));
    (dir, history)
}

fn context(root: &Path) -> AgentContext {
    let cards = card::project::card_files(root)
        .into_iter()
        .map(|path| {
            let card = Card::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
            (path, card)
        })
        .collect();
    let references = [HOUND, ASH, BUSY, GALE, DRAKE]
        .iter()
        .map(|rel| Attachment { rel: rel.to_string(), body: Body::Text { text: String::new(), cut_from: None } })
        .collect();
    let path = root.join(ASH);
    let text = std::fs::read_to_string(&path).unwrap();
    AgentContext { root: root.to_path_buf(), cards, references, active: Some((path, text)), ..Default::default() }
}

/// Who wrote what of each card the request shows, a line each.
fn authors(root: &Path) -> String {
    let context = context(root);
    let memory = super::memory::collect(&context, "hi");
    let mut out = String::new();
    for (path, authorship) in &memory.authors {
        let rel = card::paths::rel(root, path);
        let _ = writeln!(out, "{rel}: user {:?}, agent {:?}", authorship.user, authorship.agent);
    }
    out
}

/// The earlier versions of the open card and the referenced ones.
fn versions(root: &Path) -> String {
    let context = context(root);
    let mut out = String::new();
    for card in super::card_history::collect(&context, "hi") {
        let _ = writeln!(out, "{}:", card.file);
        for change in &card.changes {
            let fields: Vec<String> = change
                .fields
                .iter()
                .map(|f| format!("{} {:?}→{:?}", f.field, f.before.as_deref(), f.after.as_deref()))
                .collect();
            let when = if change.time.is_some() { "committed" } else { "now" };
            let _ = writeln!(out, "  {:?} {when} first={} {}", change.author, change.first, fields.join("; "));
        }
    }
    out
}

/// The rejected changes found, a line each.
fn rejected(history: &History) -> String {
    let mut out = String::new();
    for r in super::memory::rejected::scan(history).rejected {
        let _ = writeln!(
            out,
            "{} {:?} {} {:?}: {:?} → {:?} (asked {:?})",
            r.file,
            r.name.as_deref(),
            r.field,
            r.kind,
            r.wrote.as_deref(),
            r.kept.as_deref(),
            r.asked.as_deref()
        );
    }
    out
}

// Busy's flavor is the agent's, but in a version older than those read.
const AUTHORS: &str = r#"card/red/ash hound é.toml: user ["power"], agent ["name", "mana_cost", "type_line", "toughness", "rules_text", "flavor_text"]
card/ember_hound.toml: user ["name", "mana_cost", "type_line", "power", "toughness", "flavor_text"], agent ["rules_text"]
card/gale.toml: user ["flavor_text"], agent ["name", "mana_cost", "type_line", "power", "toughness", "rules_text"]
"#;

#[test]
fn who_wrote_what_of_each_card_shown() {
    let (dir, _history) = rich_set(false);
    let root = card::platform::canonical_or_same(dir.path());
    assert_eq!(authors(&root), AUTHORS);
}

#[test]
fn who_wrote_what_in_a_shared_set_with_a_merge() {
    let (dir, history) = rich_set(true);
    assert!(history.is_shared());
    let root = card::platform::canonical_or_same(dir.path());
    // The merged side's flavor is the user's, as it was before.
    assert_eq!(authors(&root), AUTHORS);
}

#[test]
fn the_earlier_versions_of_the_cards_a_message_is_about() {
    let (dir, _history) = rich_set(false);
    let root = card::platform::canonical_or_same(dir.path());
    assert_pinned("versions.txt", &versions(&root));
}

#[test]
fn the_earlier_versions_in_a_shared_set_with_a_merge() {
    let (dir, _history) = rich_set(true);
    let root = card::platform::canonical_or_same(dir.path());
    assert_pinned("versions-shared.txt", &versions(&root));
}

#[test]
fn the_rejected_changes_of_a_history() {
    for shared in [false, true] {
        let (_dir, history) = rich_set(shared);
        assert_pinned(if shared { "rejected-shared.txt" } else { "rejected.txt" }, &rejected(&history));
    }
}

/// `found` is as `history_reads_tests/<file>` has it; `UPDATE_PINS=1`
/// writes it there instead.
fn assert_pinned(file: &str, found: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/agent/history_reads_tests").join(file);
    if std::env::var_os("UPDATE_PINS").is_some() {
        std::fs::write(&path, found).unwrap();
    }
    assert_eq!(found, std::fs::read_to_string(&path).unwrap_or_default(), "{file}");
}

#[test]
fn the_recent_changes_of_a_history() {
    for shared in [false, true] {
        let (_dir, history) = rich_set(shared);
        let recent = super::memory::recent::prompt_section(&super::memory::recent::collect(&history), 0);
        if shared {
            // Commits of the same second on two branches come in either
            // order: each commit's lines, sorted.
            let mut commits: Vec<&str> = recent.split("\n- ").collect();
            commits.sort_unstable();
            assert_pinned("recent-shared.txt", &commits.join("\n- "));
        } else {
            assert_pinned("recent.txt", &recent);
        }
    }
}

/// Guard: what a message reads from the history takes a few git runs
/// however many cards it shows (one per card and version made a big set's
/// messages wait seconds: `docs/development.md`, "The agent").
#[test]
fn a_message_reads_the_history_in_a_few_git_runs() {
    let (dir, history) = rich_set(false);
    let root = card::platform::canonical_or_same(dir.path());
    let mut files = Vec::new();
    for ix in 0..12 {
        let file = format!("card/more_{ix}.toml");
        write(&root, &file, &card(&format!("More {ix}"), "Flying", "Mine.", "1"));
        history.commit(&format!("Edit {file}")).unwrap();
        write(&root, &file, &card(&format!("More {ix}"), "Haste", "Agent's.", "1"));
        history.commit_as(&format!("Agent: updated {file}"), Some(&agent("Haste for all"))).unwrap();
        write(&root, &file, &card(&format!("More {ix}"), "Haste, vigilance", "Agent's.", "1"));
        history.commit(&format!("Edit {file}")).unwrap();
        files.push(file);
    }
    let mut context = context(&root);
    context.references.extend(
        files
            .iter()
            .map(|rel| Attachment { rel: rel.clone(), body: Body::Text { text: String::new(), cut_from: None } }),
    );
    let before = card::history::git_runs_on_this_thread();
    let memory = super::memory::collect(&context, "hi");
    let runs = card::history::git_runs_on_this_thread() - before;
    assert_eq!(memory.authors.len(), 15, "{:?}", memory.authors);
    // Ash Hound's power, Gale's flavor (committed with the first edit)
    // and the twelve rules texts.
    assert_eq!(memory.rejected.len(), 14, "{:?}", memory.rejected);
    // The recent and rejected changes' log (one for both) and versions,
    // and the shown cards' logs and versions.
    assert!(runs <= 5, "{runs} git runs");
    let before = card::history::git_runs_on_this_thread();
    let versions = super::card_history::collect(&context, "hi");
    let runs = card::history::git_runs_on_this_thread() - before;
    assert_eq!(versions.len(), 3);
    assert!(runs <= 2, "{runs} git runs");
}

/// The earlier versions read again for the next message: the same, with
/// a commit since or an edit not committed yet showing as for a first
/// read, and a set whose history is rewritten (an older commit at the
/// top) read again too.
#[test]
fn the_earlier_versions_read_again_are_the_same_and_follow_new_commits() {
    for shared in [false, true] {
        let (dir, history) = rich_set(shared);
        let root = card::platform::canonical_or_same(dir.path());
        let first = versions(&root);
        assert_eq!(versions(&root), first, "read again");
        // An edit not committed yet, then committed by the agent.
        write(&root, HOUND, &card("Ember Hound", "Haste, trample", "It smells the coast.", "2"));
        let edited = versions(&root);
        assert_ne!(edited, first);
        assert!(edited.contains("You now"), "{edited}");
        history.commit_as(&format!("Agent: updated {HOUND}"), Some(&agent("Trample too"))).unwrap();
        let committed = versions(&root);
        assert!(committed.contains("Agent committed first=false rules_text"), "{committed}");
        assert_eq!(versions(&root), committed);
        // Back to an earlier commit (the history rewritten under the app).
        if shared {
            git(&root, &["reset", "-q", "--hard", "HEAD~1"]);
            write(&root, GALE, &card("Gale", "Flying", "The user's gale.", "1"));
            assert_eq!(versions(&root), first, "after a reset");
        }
    }
}
/// A message about cards it read the earlier versions of before reads
/// only their logs again: no version twice.
#[test]
fn the_earlier_versions_are_read_once_per_commit() {
    let (dir, history) = rich_set(false);
    let root = card::platform::canonical_or_same(dir.path());
    let read = context(&root);
    let first = super::card_history::collect(&read, "hi");
    let before = card::history::git_runs_on_this_thread();
    assert_eq!(super::card_history::collect(&read, "hi"), first);
    let runs = card::history::git_runs_on_this_thread() - before;
    assert!(runs <= 1, "{runs} git runs");
    write(&root, ASH, &card("Ash Hound", "Deathtouch", "Back from the ash.", "5"));
    history.commit(&format!("Edit {ASH}")).unwrap();
    let read = context(&root);
    let before = card::history::git_runs_on_this_thread();
    let again = super::card_history::collect(&read, "hi");
    let runs = card::history::git_runs_on_this_thread() - before;
    assert!(runs <= 2, "{runs} git runs");
    assert_ne!(again, first);
}

/// A commit in a shared set's own `.git`, made `days` ago (author and
/// committer), as the agent's when `agent`.
fn commit_days_ago(root: &Path, file: &str, text: &str, days: f64, agent: Option<&AgentMark>) {
    write(root, file, text);
    let time = super::threads::now() as f64 - days * 86_400.0;
    let date = format!("@{} +0000", time as i64);
    let summary = format!("Edit {file}");
    let message = agent.map_or(summary.clone(), |mark| mark.message(&summary));
    let out = Command::new("git")
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .args(["-c", "user.name=Fredrik", "-c", "user.email=f@example.invalid", "-c", "commit.gpgSign=false"])
        .args(["commit", "-q", "-am", &message])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

/// A message's memory has the recent and rejected changes each scan
/// finds on its own, also in a shared set whose newest commits' dates
/// are out of order (a commit dated before the recent changes' days
/// hides the newer ones under it, as `git log --since` does).
#[test]
fn a_messages_memory_has_what_each_scan_finds() {
    for shared in [false, true] {
        let (dir, _history) = rich_set(shared);
        let root = card::platform::canonical_or_same(dir.path());
        if shared {
            let mark = agent("Rework them");
            commit_days_ago(&root, HOUND, &card("Ember Hound", "Haste", "Old agent.", "2"), 10.0, Some(&mark));
            commit_days_ago(&root, HOUND, &card("Ember Hound", "Haste", "Old user.", "2"), 9.9, None);
            commit_days_ago(&root, DRAKE, &card("Wind Drake", "Flying", "Agent's wind.", "2"), 3.0, Some(&mark));
            commit_days_ago(&root, BUSY, &card("Busy", "R23", "Agent's.", "1"), 8.0, None);
            commit_days_ago(&root, DRAKE, &card("Wind Drake", "Flying", "My wind.", "2"), 1.0, None);
        }
        let memory = super::memory::collect(&context(&root), "hi");
        let history = super::memory::history_of(&root).unwrap();
        assert_eq!(memory.recent, super::memory::recent::collect(&history), "shared {shared}");
        assert_eq!(memory.rejected, super::memory::rejected::scan(&history).rejected, "shared {shared}");
        if shared {
            let files: Vec<&str> =
                memory.recent.iter().flat_map(|commit| commit.files.iter().map(|file| file.file.as_str())).collect();
            assert_eq!(files, [DRAKE], "the newest commit's only: the one under it is dated 8 days ago");
        }
    }
}
