//! Timing of what sending a message to the agent does off the main thread
//! on a big set (`docs/development.md`, "The agent"): reading the cards,
//! the earlier versions and the memory from the history, the prompt, the
//! repair round's checks and the tool server's searches. Ignored; run
//! alone in release:
//!
//! `cargo test --release -p app --bins agent::perf_tests -- --ignored --nocapture --test-threads 1`

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::json;

use super::AgentContext;

/// The eval fixture with the big set (about 170 cards).
fn big_set() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../evals/fixtures/big-set")
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let path = entry.path();
        let dest = to.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &dest);
        } else {
            std::fs::copy(&path, &dest).unwrap();
        }
    }
}

/// The big set grown to `cards` cards with renamed copies ("… Mk2"), in
/// a new folder.
pub(crate) fn set_of(cards: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    grow(dir.path(), cards);
    dir
}

/// The big set grown to `cards` cards in `dir`.
fn grow(dir: &Path, cards: usize) {
    copy_dir(&big_set(), dir);
    let originals: Vec<PathBuf> = card::project::card_files(dir);
    let mut made = originals.len();
    let mut round = 2;
    while made < cards {
        for path in &originals {
            if made >= cards {
                break;
            }
            let text = std::fs::read_to_string(path).unwrap();
            let mut renamed = false;
            let text: String = text
                .lines()
                .map(|line| match line.strip_prefix("name = \"") {
                    Some(rest) if !renamed => {
                        renamed = true;
                        format!("name = \"{} Mk{round}\"\n", rest.trim_end_matches('"'))
                    }
                    _ if line.starts_with("collector_number") => String::new(),
                    _ => format!("{line}\n"),
                })
                .collect();
            let stem = path.file_stem().unwrap().to_string_lossy();
            std::fs::write(path.with_file_name(format!("{stem}_mk{round}.toml")), text).unwrap();
            made += 1;
        }
        round += 1;
    }
}

/// Gives the set at `root` a history: the set, then `steps` commits that
/// each change a card's rules text, every other one as the agent's.
pub(crate) fn with_history(root: &Path, steps: usize) {
    let history = card::history::History::open(root).unwrap();
    history.commit("Open the set").unwrap();
    let cards = card::project::card_files(root);
    for step in 0..steps {
        let path = &cards[(step * 7) % cards.len()];
        let text = std::fs::read_to_string(path).unwrap();
        let text = match text.find("rules_text = \"") {
            Some(at) => format!("{}rules_text = \"Step {step}. {}", &text[..at], &text[at + 14..]),
            None => format!("{text}flavor_text = \"Step {step}.\"\n"),
        };
        std::fs::write(path, text).unwrap();
        let files = vec![card::paths::rel(root, path)];
        if step % 2 == 0 {
            let mark = card::attribution::AgentMark::new("codex", "perf", "Perf <perf@example.invalid>")
                .with_prompt(&format!("Make card {step} better"));
            history.commit_files_as(&card::history::describe("Agent: updated", &files), &files, Some(&mark)).unwrap();
        } else {
            history.commit_files(&card::history::describe("Edit", &files), &files).unwrap();
        }
    }
}

/// The context a sent message gets, as `panel/run.rs` reads it.
fn context_for(root: &Path, message: &str) -> AgentContext {
    let mut context = crate::agent_eval::context(root, Some("card/ashen_leech.toml"), &[]).unwrap();
    context.versions = super::card_history::collect(&context, message);
    context.edited = super::working_on::collect_edited(&context.root);
    context.memory = super::memory::collect(&context, message);
    context
}

/// Lines in the file `GIT_COUNT_FILE` names: a `git` on the `PATH` that
/// writes a line per run there counts the git processes.
fn git_runs() -> usize {
    std::env::var_os("GIT_COUNT_FILE")
        .and_then(|file| std::fs::read_to_string(file).ok())
        .map_or(0, |text| text.lines().count())
}

/// `runs` timings of `f`: the first (cold caches), the best and the
/// middle one, and the git processes the first run started.
fn time<T>(runs: usize, mut f: impl FnMut() -> T) -> [Duration; 3] {
    let gits = git_runs();
    let mut all: Vec<Duration> = Vec::new();
    for run in 0..runs {
        let started = Instant::now();
        std::hint::black_box(f());
        all.push(started.elapsed());
        if run == 0 {
            GITS.store(git_runs() - gits, std::sync::atomic::Ordering::Relaxed);
        } else if run == runs - 1 {
            LATER.store(
                (git_runs() - gits - GITS.load(std::sync::atomic::Ordering::Relaxed)) / (runs - 1).max(1),
                std::sync::atomic::Ordering::Relaxed,
            );
        }
    }
    let first = all[0];
    all.sort();
    [first, all[0], all[runs / 2]]
}

static GITS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static LATER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn report(what: &str, [first, best, middle]: [Duration; 3]) {
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    let gits = GITS.swap(0, std::sync::atomic::Ordering::Relaxed);
    let later = LATER.swap(0, std::sync::atomic::Ordering::Relaxed);
    eprintln!(
        "{what:<40} first {:>7.1} ms  best {:>7.1} ms  median {:>7.1} ms  git runs {gits}, then {later}",
        ms(first),
        ms(best),
        ms(middle)
    );
}

const MESSAGES: [&str; 4] = [
    "Make three more red common creatures for the aggro deck",
    "Give the blue fliers a better curve and fix ashen_leech.toml",
    "Write a legendary Merfolk Druid from the lore of the Tidebound",
    "Translate the black commons to Swedish",
];

#[test]
#[ignore = "timing; run alone in release"]
fn time_sending_a_message() {
    for cards in [168, 400] {
        let set = set_of(cards);
        let root = card::platform::canonical_or_same(set.path());
        with_history(&root, 60);
        eprintln!("--- {cards} cards, 60 commits");
        report("read the cards", time(5, || crate::agent_eval::context(&root, None, &[]).unwrap()));
        let context = crate::agent_eval::context(&root, Some("card/ashen_leech.toml"), &[]).unwrap();
        let message = MESSAGES[0];
        report("relevance::top_cards", time(5, || super::relevance::top_cards(&context, message)));
        report("card_history::collect", time(3, || super::card_history::collect(&context, message)));
        report("working_on::collect_edited", time(3, || super::working_on::collect_edited(&context.root)));
        report("memory::collect", time(3, || super::memory::collect(&context, message)));
        let history = super::memory::history_of(&root).unwrap();
        report("  news::load", time(3, || card::news::load(&history, 0).unwrap()));
        report("  history.me", time(3, || history.me()));
        report("  recent::collect", time(3, || super::memory::recent::collect(&history)));
        report("  rejected::scan", time(3, || super::memory::rejected::scan(&history)));
        let shown = super::relevance::top_cards(&context, message);
        eprintln!("  ({} cards shown)", shown.len());
        let cards: Vec<(String, String)> = shown
            .iter()
            .map(|ranked| (card::paths::rel(&root, &ranked.path), std::fs::read_to_string(&ranked.path).unwrap()))
            .collect();
        report("  authorship::of_each shown", time(3, || super::memory::authorship::of_each(&history, &cards)));
        report("  one file_log", time(5, || history.file_log("card/ashen_leech.toml", 0, 20).unwrap()));
        let files: Vec<String> = cards.iter().map(|(rel, _)| rel.clone()).collect();
        report("  file_logs of those", time(5, || history.file_logs(&files, 20)));
        let full = context_for(&root, message);
        for message in MESSAGES {
            let short: String = message.chars().take(24).collect();
            report(&format!("user_prompt \"{short}\""), time(5, || super::prompt::user_prompt(&full, &[], message)));
        }
        // A turn's prompt work: built apart for each use (as before
        // `prompt::Parts`), and once.
        let chat: Vec<(super::Role, String)> = (0..6)
            .map(|ix| (if ix % 2 == 0 { super::Role::User } else { super::Role::Agent }, format!("m{ix}")))
            .collect();
        let message = MESSAGES[0];
        report(
            "one-shot turn, built apart",
            time(5, || {
                let input = super::prompt::user_prompt(&full, &chat, message);
                (input, super::session::plan_of(&full, &chat, message, None))
            }),
        );
        report(
            "one-shot turn, built once",
            time(5, || {
                let parts = super::prompt::Parts::of(&full, message, true);
                super::prompt::prompt_and_plan(&parts, &chat, message)
            }),
        );
        let seed = super::session::compaction::Seed { recent: chat.clone(), ..Default::default() };
        report(
            "new session turn, built apart",
            time(5, || {
                let input = super::session::compaction::seed_prompt(&full, &seed, message, None);
                let plan = super::session::plan_of(&full, &chat, message, None);
                (input, plan, super::session::diff::record(&full, &chat, message))
            }),
        );
        report(
            "new session turn, built once",
            time(5, || {
                let parts = super::prompt::Parts::of(&full, message, true);
                let sections = parts.sections(message);
                let input = super::session::compaction::seed_prompt_with(&sections, &seed, message, None);
                (input, parts.plan_for(&chat, message), super::session::diff::record_of(&sections, &chat))
            }),
        );
        let files = ["card/ashen_leech.toml", "card/ashen_embalmer.toml"];
        let applied: Vec<super::Applied> =
            files.iter().map(|file| super::Applied::new("Updated", PathBuf::from(file))).collect();
        report("check::check (2 files)", time(3, || super::check::check(&root, &applied)));
        let tool = |name: &str, args: serde_json::Value| {
            let root = root.clone();
            let name = name.to_string();
            move || super::tools::calls::call(&root, &name, &args).unwrap()
        };
        report("tool search_cards", time(5, tool("search_cards", json!({"query": "flying", "color": "U"}))));
        report("tool search_lore", time(5, tool("search_lore", json!({"query": "Tidebound"}))));
        report("tool read_card", time(5, tool("read_card", json!({"name": "Ashen Leech"}))));
        let toml = std::fs::read_to_string(root.join("card/ashen_leech.toml")).unwrap();
        report("tool check_fit", time(5, tool("check_fit", json!({"toml": toml}))));
        report("tool lint_card", time(5, tool("lint_card", json!({"file": "ashen_leech.toml"}))));
        report("tool set_facts", time(5, tool("set_facts", json!({}))));
    }
}

/// Builds the prompt for a message on a 400-card set for `PERF_SECONDS`
/// (10) seconds, to profile with `sample`.
#[test]
#[ignore = "profiling; run alone in release"]
fn build_prompts_for_a_while() {
    let set = set_of(400);
    let root = card::platform::canonical_or_same(set.path());
    with_history(&root, 10);
    let context = context_for(&root, MESSAGES[0]);
    let seconds: u64 = std::env::var("PERF_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(10);
    let started = Instant::now();
    let mut built = 0;
    while started.elapsed() < Duration::from_secs(seconds) {
        for message in MESSAGES {
            std::hint::black_box(super::prompt::user_prompt(&context, &[], message));
            built += 1;
        }
    }
    eprintln!("{built} prompts in {seconds} s: {:.1} ms each", seconds as f64 * 1e3 / built as f64);
}

/// Writes the prompts for a few messages on the big set and a 400-card
/// one (in `PERF_PROMPTS_DIR`, the sets in it too, so their paths are the
/// same every run) to compare two builds' prompts byte for byte.
#[test]
#[ignore = "writes files; for comparing builds"]
fn write_prompts() {
    let Some(out) = std::env::var_os("PERF_PROMPTS_DIR").map(PathBuf::from) else { return };
    let messages = [
        MESSAGES[0],
        MESSAGES[1],
        MESSAGES[2],
        MESSAGES[3],
        "Write flavor text for every Merfolk",
        "Fill the gaps in the set",
        "Make Ashen Leech a rare and give it lifelink",
        "hi",
    ];
    // The last with the sample set's print runs and boosters.
    for (cards, print) in [(168, false), (400, false), (168, true)] {
        let root = out.join(format!("set-{cards}{}", if print { "-print" } else { "" }));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        grow(&root, cards);
        if print {
            let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
            copy_dir(&sample.join("print runs"), &root.join("print runs"));
            copy_dir(&sample.join("boosters"), &root.join("boosters"));
        }
        for history in [false, true] {
            if history {
                with_history(&root, 12);
            }
            for open in [None, Some("card/ashen_leech.toml")] {
                let mut context = crate::agent_eval::context(&root, open, &[]).unwrap();
                for (ix, message) in messages.iter().enumerate() {
                    if history {
                        context.versions = super::card_history::collect(&context, message);
                        context.memory = super::memory::collect(&context, message);
                    }
                    let name = format!(
                        "{cards}{}-{}-{}-{ix}",
                        if print { "-print" } else { "" },
                        if history { "history" } else { "plain" },
                        open.is_some()
                    );
                    let prompt = super::prompt::user_prompt(&context, &[], message);
                    let sections: String = super::prompt::sections(&context, message, false)
                        .iter()
                        .map(|section| format!("[{} {:?}]\n{}", section.key, section.skipped, section.text))
                        .collect();
                    let plan = super::prompt::plan(&context, &[], message).summary();
                    std::fs::write(out.join(format!("{name}.prompt.txt")), prompt).unwrap();
                    std::fs::write(out.join(format!("{name}.sections.txt")), sections).unwrap();
                    std::fs::write(out.join(format!("{name}.plan.txt")), plan).unwrap();
                }
            }
        }
    }
}
