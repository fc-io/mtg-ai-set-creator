//! The agent's renames in a workspace ([`super::agent_rename`]): the
//! card's art versions and the print runs' references follow, an open tab
//! too, many renames are one history commit, Undo moves everything back,
//! and a review list's renames and updates work in either order.

use std::path::{Path, PathBuf};
use std::time::Instant;

use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::Workspace;
use super::tests::{card, workspace};
use crate::agent::AgentAction;
use crate::agent::review::{self, ReviewStatus};

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap_or_default()
}

/// A print run naming `cards`.
fn run(cards: &[String]) -> String {
    let cards: Vec<String> = cards.iter().map(|card| format!("\"{card}\"")).collect();
    format!(
        "name = \"R\"\nkind = \"print-run\"\n\n[generated]\nrecipe = \"x\"\n\n[[generated.group]]\nlabel = \"R\"\ncards = [{}]\n",
        cards.join(", ")
    )
}

/// The newest `n` history commits: message and files (status, path).
fn commits(workspace: &Entity<Workspace>, n: usize, cx: &mut VisualTestContext) -> Vec<(String, Vec<(char, String)>)> {
    cx.run_until_parked();
    workspace.read_with(cx, |this, _| {
        let history = this.history.clone().unwrap();
        let history = history.lock().unwrap();
        history.log(0, n).unwrap().into_iter().map(|commit| (commit.entry.message, commit.files)).collect()
    })
}

/// Commits what the test wrote, so the next commit is the agent's alone.
fn settle(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    workspace.update(cx, |this, _| this.commit_history_now(Some("Test set")));
}

fn tab_paths(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<PathBuf> {
    workspace.read_with(cx, |this, cx| {
        this.all_items()
            .filter_map(|tab| match tab {
                super::TabItem::Card(tab) => Some(tab.read(cx).path().to_path_buf()),
                _ => None,
            })
            .collect()
    })
}

/// `i` as letters (0 → a, 26 → ba): art matches names by their letters.
fn letters(mut i: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'a' + (i % 26) as u8) as char);
        i /= 26;
        if i == 0 {
            return out;
        }
    }
}

#[gpui_kit::test]
fn renaming_a_card_takes_its_art_print_runs_and_tab_along_and_undo_brings_them_back(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["singe", "bolt"], cx);
    // The set's folder as the workspace names it (macOS resolves /tmp).
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let original = "name = \"Sveda\"\ntype_line = \"Instant\"\nart = \"card art/singe.png\"\nprinted_art = [2]\n";
    write(&root, "card/singe.toml", original);
    write(&root, "card art/singe.png", "v1");
    write(&root, "card art/singe-2.png", "v2");
    write(&root, "card art/bolt.png", "bolt");
    write(&root, "print runs/r.toml", &run(&["singe".into(), "bolt".into()]));
    let (singe, sveda) = (card(&workspace, "singe", cx), card(&workspace, "sveda", cx));
    workspace.update_in(cx, |this, window, cx| this.open_path(singe.clone(), window, cx));
    settle(&workspace, cx);

    // The rename, and an update naming the card by its new path (as a
    // parsed answer has it): the update is written first, to the file as
    // it is, then the rename takes the card and its art along.
    let updated = original.replace("type_line = \"Instant\"\n", "type_line = \"Instant\"\nflavor_text = \"Hett.\"\n");
    let actions = vec![
        AgentAction::UpdateCard { path: sveda.clone(), text: updated },
        AgentAction::Rename { from: singe.clone(), to: sveda.clone() },
    ];
    let applied = workspace
        .update_in(cx, |this, window, cx| this.apply_agent_actions(actions, &Default::default(), window, cx))
        .unwrap();
    let chips: Vec<_> = applied.iter().map(|chip| (chip.verb, chip.path.clone())).collect();
    assert_eq!(chips, [("Updated", singe.clone()), ("Renamed", sveda.clone())]);
    assert_eq!(applied[1].changes, ["from card/singe.toml, with 2 art versions"]);
    assert!(!singe.exists() && !root.join("card art/singe.png").exists());
    assert_eq!((read(&root, "card art/sveda.png"), read(&root, "card art/sveda-2.png")), ("v1".into(), "v2".into()));
    let text = read(&root, "card/sveda.toml");
    assert!(text.contains("art = \"card art/sveda.png\"") && text.contains("printed_art = [2]"), "{text}");
    assert!(text.contains("flavor_text = \"Hett.\""), "{text}");
    let run_text = read(&root, "print runs/r.toml");
    assert!(run_text.contains("\"sveda\"") && !run_text.contains("singe"), "{run_text}");
    // The open tab follows, with the new text.
    assert!(tab_paths(&workspace, cx).contains(&sveda));
    // One history commit, which git sees as renames.
    let (message, files) = commits(&workspace, 1, cx).remove(0);
    assert_eq!(message, "Agent: updated card/singe.toml, renamed card/singe.toml to card/sveda.toml");
    for (status, file) in [('D', "card/singe.toml"), ('A', "card/sveda.toml"), ('A', "card art/sveda-2.png")] {
        assert!(files.contains(&(status, file.to_string())), "{status} {file}: {files:?}");
    }
    let renames = git_renames(&root);
    assert!(renames.contains(&("card/singe.toml".into(), "card/sveda.toml".into())), "{renames:?}");
    assert!(renames.contains(&("card art/singe-2.png".into(), "card art/sveda-2.png".into())), "{renames:?}");

    // Undo, last first: the files back where they were, then the text
    // from before.
    let undone = workspace.update_in(cx, |this, window, cx| this.undo_agent_reply(&mut applied.clone(), window, cx));
    assert_eq!(undone, 2);
    assert_eq!(read(&root, "card/singe.toml"), original);
    assert!(
        !sveda.exists() && root.join("card art/singe-2.png").is_file() && root.join("card art/singe.png").is_file()
    );
    assert!(read(&root, "print runs/r.toml").contains("\"singe\""));
    assert!(tab_paths(&workspace, cx).contains(&singe));
    assert!(commits(&workspace, 1, cx)[0].0.starts_with("Undo Agent: updated card/singe.toml, renamed"));
}

/// The renames the history's last commit holds, as git detects them.
fn git_renames(root: &Path) -> Vec<(String, String)> {
    let git_dir = root.join(card::history::APP_DIR).join("history.git");
    let out = std::process::Command::new("git")
        .arg(format!("--git-dir={}", git_dir.display()))
        .arg(format!("--work-tree={}", root.display()))
        .args(["diff", "-M", "--name-status", "HEAD~1", "HEAD"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split('\t').collect();
            (parts.len() == 3 && parts[0].starts_with('R')).then(|| (parts[1].to_string(), parts[2].to_string()))
        })
        .collect()
}

/// `n` cards named in another language than their files, each with art,
/// in a print run; all renamed after their names in one answer.
fn rename_many(n: usize, cx: &mut TestAppContext) {
    let names: Vec<String> = (0..n).map(|i| format!("card_{}", letters(i))).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let (workspace, cx, _dir) = workspace(&refs, cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    for name in &names {
        let translated = name.replacen("card_", "Kort ", 1);
        write(&root, &format!("card/{name}.toml"), &format!("name = \"{translated}\"\ntype_line = \"Creature\"\n"));
        write(&root, &format!("card art/{name}.png"), name);
    }
    write(&root, "print runs/r.toml", &run(&names));
    // A few open tabs follow too.
    for name in &names[..3] {
        let path = card(&workspace, name, cx);
        workspace.update_in(cx, |this, window, cx| this.open_path(path, window, cx));
    }
    settle(&workspace, cx);
    let before = commits(&workspace, 1, cx);
    let new_name = |name: &str| name.replacen("card_", "kort_", 1);
    let actions: Vec<AgentAction> = names
        .iter()
        .map(|name| AgentAction::Rename { from: card(&workspace, name, cx), to: card(&workspace, &new_name(name), cx) })
        .collect();
    // In one batch, as an answer's renames are.
    let (first, rest) = crate::agent::actions::batch(actions);
    assert!(rest.is_empty());
    let started = Instant::now();
    let applied = workspace
        .update_in(cx, |this, window, cx| this.apply_agent_actions(first, &Default::default(), window, cx))
        .unwrap();
    let took = started.elapsed();
    eprintln!("{n} agent renames (each card with its art, a print run, 3 open tabs) applied in {took:?}");
    assert_eq!(applied.len(), n);
    assert!(took.as_secs() < 10, "{n} renames took {took:?}");
    for name in [&names[0], &names[n / 2], &names[n - 1]] {
        let new = new_name(name);
        assert!(!root.join(format!("card/{name}.toml")).exists());
        assert_eq!(read(&root, &format!("card art/{new}.png")), *name);
    }
    let run_text = read(&root, "print runs/r.toml");
    assert!(!run_text.contains("card_") && run_text.contains(&format!("\"{}\"", new_name(&names[n - 1]))));
    let tabs = tab_paths(&workspace, cx);
    assert!(names[..3].iter().all(|name| tabs.contains(&card(&workspace, &new_name(name), cx))), "{tabs:?}");
    // One history commit for them all, right after the set's.
    let log = commits(&workspace, 2, cx);
    assert_eq!(log[1].0, before[0].0);
    assert_eq!(
        log[0].0,
        format!(
            "Agent: renamed card/card_a.toml to card/kort_a.toml, renamed card/card_b.toml to card/kort_b.toml, and {} more",
            n - 2
        )
    );
    // card + art, each deleted and added, and the run.
    assert_eq!(log[0].1.len(), n * 4 + 1);
    // Undo puts every file back, in one more commit.
    let undone = workspace.update_in(cx, |this, window, cx| this.undo_agent_reply(&mut applied.clone(), window, cx));
    assert_eq!(undone, n);
    assert!(names.iter().all(|name| root.join(format!("card/{name}.toml")).is_file()));
    assert!(read(&root, "print runs/r.toml").contains("\"card_a\""));
    assert_eq!(commits(&workspace, 3, cx)[2].0, before[0].0);
}

#[gpui_kit::test]
fn fifty_renames_apply_as_one_history_commit(cx: &mut TestAppContext) {
    rename_many(50, cx);
}

#[gpui_kit::test]
fn three_hundred_renames_apply_as_one_history_commit(cx: &mut TestAppContext) {
    rename_many(300, cx);
}

/// A review list for `answer`'s actions, as the panel makes it.
fn review_list(workspace: &Entity<Workspace>, answer: &str, cx: &mut VisualTestContext) -> Vec<review::ReviewItem> {
    let answer = format!("Done.\n```actions\n{{\"actions\": [{answer}]}}\n```");
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let reply =
        workspace.read_with(cx, |this, cx| crate::agent::actions::parse_reply(&this.agent_context(cx), &answer));
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    workspace.read_with(cx, |this, cx| review::split(reply.actions, &root, |path| this.card_text_now(path, cx)).1)
}

/// Accepts the items `chosen` picks, as the panel's Accept does.
fn accept(
    workspace: &Entity<Workspace>,
    list: &mut [review::ReviewItem],
    chosen: impl Fn(usize) -> bool,
    cx: &mut VisualTestContext,
) {
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let actions = review::decide(list, &root, chosen, false);
    workspace
        .update_in(cx, |this, window, cx| this.apply_agent_actions(actions, &Default::default(), window, cx))
        .unwrap();
}

#[gpui_kit::test]
fn a_review_lists_rename_and_update_can_be_accepted_in_either_order(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["singe", "bolt", "ember", "spark"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let mut list = review_list(
        &workspace,
        r#"{"type": "rename_card", "filename": "singe.toml", "to": "sveda.toml"},
           {"type": "set_fields", "filename": "sveda.toml", "fields": {"flavor_text": "Hett."}},
           {"type": "rename_card", "filename": "bolt.toml", "to": "blixt.toml"},
           {"type": "set_fields", "filename": "bolt.toml", "fields": {"flavor_text": "Snabb."}}"#,
        cx,
    );
    assert_eq!(list.len(), 4);
    // singe: the rename, then the update, which goes to the new name.
    accept(&workspace, &mut list, |ix| ix == 0, cx);
    accept(&workspace, &mut list, |ix| ix == 1, cx);
    assert!(read(&root, "card/sveda.toml").contains("Hett.") && !root.join("card/singe.toml").exists());
    // bolt: the update first, to the old name, then the rename takes it.
    accept(&workspace, &mut list, |ix| ix == 3, cx);
    assert!(read(&root, "card/bolt.toml").contains("Snabb."));
    accept(&workspace, &mut list, |ix| ix == 2, cx);
    assert!(read(&root, "card/blixt.toml").contains("Snabb.") && !root.join("card/bolt.toml").exists());
    assert!(list.iter().all(|item| item.status == ReviewStatus::Accepted));

    // A rejected rename leaves its card where it is, its update there;
    // Accept all on the rest renames the other, its update with it.
    let mut list = review_list(
        &workspace,
        r#"{"type": "set_fields", "filename": "glod.toml", "fields": {"flavor_text": "Varm."}},
           {"type": "rename_card", "filename": "ember.toml", "to": "glod.toml"},
           {"type": "rename_card", "filename": "spark.toml", "to": "gnista.toml"},
           {"type": "set_fields", "filename": "gnista.toml", "fields": {"flavor_text": "Liten."}}"#,
        cx,
    );
    list[2].status = ReviewStatus::Rejected;
    accept(&workspace, &mut list, |_| true, cx);
    assert!(read(&root, "card/glod.toml").contains("Varm.") && !root.join("card/ember.toml").exists());
    assert!(read(&root, "card/spark.toml").contains("Liten.") && !root.join("card/gnista.toml").exists());
    assert_eq!(list[2].status, ReviewStatus::Rejected);
}
