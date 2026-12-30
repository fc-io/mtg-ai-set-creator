use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::*;

/// What in the code sends something to an AI: a file with one of these
/// (outside its tests) must name the prompt with an `AI prompt:` marker.
const SENDS: [&str; 6] =
    ["agent.ask(", ".ask_fresh(", "self.ask(&", "backend.reply(", "\"--system-prompt\"", "developer_instructions="];

/// The sample set in a folder of its own: building the examples opens its
/// history, which is made there, never in the repository's
/// `examples/sample-set`.
fn sample_set() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let root = sync::sample::checkout::copy(&from, dir.path()).unwrap();
    (dir, root)
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") && !path.to_string_lossy().ends_with("_tests.rs") {
            out.push(path);
        }
    }
}

/// Each source file's text before its tests.
fn code() -> Vec<(PathBuf, String)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for krate in ["app", "sync", "card"] {
        sources(&crates.join(krate).join("src"), &mut files);
    }
    files
        .into_iter()
        .filter(|path| !path.starts_with(crates.join("app/src/ai_prompts")))
        .map(|path| {
            let text = std::fs::read_to_string(&path).unwrap();
            let code = text.split("#[cfg(test)]").next().unwrap_or_default().to_string();
            (path, code)
        })
        .collect()
}

fn markers(code: &str) -> Vec<String> {
    code.match_indices("AI prompt: ")
        .map(|(at, found)| {
            code[at + found.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect()
        })
        .collect()
}

#[test]
fn every_prompt_is_registered_and_every_sender_names_one() {
    let docs = all();
    let ids: BTreeSet<&str> = docs.iter().map(|doc| doc.id).collect();
    assert_eq!(ids.len(), docs.len(), "ids are unique");
    let mut marked = BTreeSet::new();
    for (path, code) in code() {
        let found = markers(&code);
        for id in &found {
            assert!(ids.contains(id.as_str()), "{}: `AI prompt: {id}` isn't in ai_prompts::all()", path.display());
        }
        if let Some(send) = SENDS.iter().find(|send| code.contains(*send)) {
            assert!(
                !found.is_empty(),
                "{} sends to an AI ({send}) without an `AI prompt: <id>` comment naming a prompt in ai_prompts::all()",
                path.display()
            );
        }
        marked.extend(found);
    }
    for id in ids {
        assert!(marked.contains(id), "{id} has no `AI prompt: {id}` marker in the code");
    }
}

#[test]
fn every_section_has_its_text_and_an_offline_example() {
    let (_dir, root) = sample_set();
    let angel = root.join("card/serra_angel.toml");
    let sample = Sample::load(&root, Some(&angel));
    assert!(sample.card_open);
    let empty = Sample::default();
    for doc in all() {
        assert!(!(doc.fixed)().trim().is_empty(), "{}", doc.id);
        assert!(!doc.purpose.is_empty() && !doc.backend.is_empty() && !doc.dynamic.is_empty(), "{}", doc.id);
        assert!(!(doc.example)(&sample).trim().is_empty(), "{}", doc.id);
        // No set, no cards: still something to show, no panic.
        assert!(!(doc.example)(&empty).trim().is_empty(), "{}", doc.id);
    }
}

/// With the sample set open, every example on Help ▸ AI Prompts is built:
/// none says it couldn't be or that the set has no cards, and a game
/// role's example is its request, its instructions included.
#[test]
fn every_example_builds_from_the_sample_set_without_an_error() {
    let (_dir, root) = sample_set();
    let angel = root.join("card/serra_angel.toml");
    let sample = Sample::load(&root, Some(&angel));
    for doc in all() {
        let example = (doc.example)(&sample);
        assert!(!example.contains(EXAMPLE_FAILED) && !example.contains(game::NO_CARDS), "{}: {example}", doc.id);
        if doc.id.starts_with("game-") {
            assert!(example.contains(&(doc.fixed)()), "{}: {example}", doc.id);
        }
    }
}

#[test]
fn the_texts_are_the_ones_the_app_sends() {
    let docs = all();
    let doc = |id: &str| docs.iter().find(|doc| doc.id == id).unwrap();
    assert_eq!((doc("agent-system").fixed)(), crate::agent::guide::whole());
    let codex_art = (doc("codex-art").fixed)();
    assert!(codex_art.contains(art::codex::INSTRUCTIONS) && codex_art.contains(art::codex::IMAGE_INSTRUCTIONS.trim()));
    let art_prompt = (doc("art-prompt").fixed)();
    for role in art::role::Role::ALL {
        assert!(art_prompt.contains(&role.note(1)), "{role:?}");
    }
    assert!(art_prompt.contains(art::prompt::REFERENCES_AFTER_IMAGES_NOTE));
    assert!((doc("art-prompt").fixed)().contains(&art::prompt::default_style()));

    let (_dir, root) = sample_set();
    let angel = root.join("card/serra_angel.toml");
    let sample = Sample::load(&root, Some(&angel));
    let card = Card::from_toml(&std::fs::read_to_string(&angel).unwrap()).unwrap();
    let art = (doc("art-prompt").example)(&sample);
    assert!(art.ends_with(&art::prompt::art_prompt(&card, &sample.context.set, &root)), "{art}");
    assert!(art.contains("Serra Angel"));
    let current = (doc("art-prompt").current.unwrap())(&sample);
    assert!(current.contains(sample.context.set.art_style.trim()) && current.contains("Avoid:"), "{current}");
    let request = (doc("agent-request").example)(&sample);
    assert!(request.contains(SAMPLE_MESSAGE) && request.contains("# The open card: serra_angel.toml"), "{request}");
    let codex = (doc("agent-system").example)(&sample);
    assert_eq!(codex, codex_cli::developer_instructions(false));
}
