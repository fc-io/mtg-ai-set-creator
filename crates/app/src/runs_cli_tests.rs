//! The `runs`/`boosters` and `print` subcommands' arguments and which
//! print file a name picks, on a set in a temporary folder.

use std::path::{Path, PathBuf};

use super::*;

fn set() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    std::fs::create_dir(dir.path().join("card")).unwrap();
    for (file, rarity) in [("bolt", "common"), ("dragon", "rare"), ("elf", "uncommon")] {
        let text = format!("name = \"{file}\"\ntype_line = \"Instant\"\nrarity = \"{rarity}\"\n");
        std::fs::write(dir.path().join(format!("card/{file}.toml")), text).unwrap();
    }
    dir
}

fn args(root: &Path, rest: &[&str]) -> Vec<String> {
    std::iter::once(root.display().to_string()).chain(rest.iter().map(|arg| arg.to_string())).collect()
}

fn touch(root: &Path, rel: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "kind = \"print-run\"\n").unwrap();
}

#[test]
fn new_takes_its_name_and_flags_in_any_order() {
    let dir = set();
    let root = dir.path();
    let new = ["new", "--seed", "7", "Big Run", "--template", "rare-mythic", "--sheets", "2"];
    try_run(Folder::Runs, &args(root, &new)).unwrap();
    let text = std::fs::read_to_string(root.join("print runs/big-run.toml")).unwrap();
    assert!(text.contains("seed = 7"), "{text}");
    try_run(Folder::Runs, &args(root, &["list"])).unwrap();
}

#[test]
fn bad_flags_say_what_they_take() {
    let dir = set();
    let root = dir.path();
    let err = |rest: &[&str]| format!("{:#}", try_run(Folder::Runs, &args(root, rest)).unwrap_err());
    assert_eq!(err(&["new", "X", "--template", "rare-mythic", "--seed", "x"]), "--seed takes a whole number");
    assert_eq!(
        err(&["new", "X", "--template", "rare-mythic", "--sheets", "0"]),
        "--sheets takes a number from 1 to 999"
    );
    assert!(err(&["new", "X"]).starts_with("say which template: --template "), "{}", err(&["new", "X"]));
    assert!(err(&["new", "X", "--template", "nope"]).starts_with("--template is one of "));
    assert!(err(&["frobnicate"]).starts_with("usage: mtg-ai-set-creator runs <set-dir>"));
    assert!(err(&["new"]).starts_with("usage: "));
    let boosters = format!("{:#}", try_run(Folder::Boosters, &args(root, &["size", "x"])).unwrap_err());
    assert_eq!(boosters, "size takes a number of boosters from 1 to 999");
}

#[test]
fn pick_finds_a_stem_a_prefixed_name_or_a_name_only_one_file_has() {
    let dir = set();
    let root = dir.path();
    assert_eq!(format!("{:#}", pick(root, Folder::Runs, None).unwrap_err()), "the set has no print runs/ files yet");
    touch(root, "print runs/rares.toml");
    assert_eq!(pick(root, Folder::Runs, None).unwrap(), "rares");
    touch(root, "print runs/events/draft.toml");
    touch(root, "print runs/events/rares.toml");
    assert_eq!(
        format!("{:#}", pick(root, Folder::Runs, None).unwrap_err()),
        "print runs/ has 3 files; say which: events/draft, events/rares, rares"
    );
    assert_eq!(pick(root, Folder::Runs, Some("rares")).unwrap(), "rares", "the stem beats a plain name");
    assert_eq!(pick(root, Folder::Runs, Some("print runs/rares.toml")).unwrap(), "rares");
    assert_eq!(pick(root, Folder::Runs, Some("draft")).unwrap(), "events/draft");
    assert_eq!(pick(root, Folder::Runs, Some("events/draft")).unwrap(), "events/draft");
    assert_eq!(
        format!("{:#}", pick(root, Folder::Runs, Some("nope")).unwrap_err()),
        "no print runs/nope.toml (there: events/draft, events/rares, rares)"
    );
}

#[test]
fn print_picks_a_booster_file_first() {
    let dir = set();
    let root = dir.path();
    let err = |name: Option<&str>| format!("{:#}", crate::print_cli::pick_file(root, name).unwrap_err());
    assert!(err(None).starts_with("the set has no print runs or boosters"), "{}", err(None));
    touch(root, "print runs/draft.toml");
    let pick = |name: Option<&str>| crate::print_cli::pick_file(root, name).unwrap();
    assert_eq!(pick(None), root.join("print runs/draft.toml"));
    touch(root, "boosters/draft.toml");
    touch(root, "print runs/events/sealed.toml");
    assert_eq!(
        err(None),
        "the set has 3 print files; say which: print runs/draft.toml, print runs/events/sealed.toml, boosters/draft.toml"
    );
    assert_eq!(pick(Some("draft")), root.join("boosters/draft.toml"));
    assert_eq!(pick(Some("print runs/draft")), root.join("print runs/draft.toml"));
    assert_eq!(pick(Some("sealed.toml")), root.join("print runs/events/sealed.toml"));
    assert_eq!(err(Some("boosters/sealed")), "no booster file or print run named sealed");
    let _: PathBuf = pick(Some("events/sealed"));
}
