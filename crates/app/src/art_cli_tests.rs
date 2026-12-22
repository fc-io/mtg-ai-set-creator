//! `generate-art --all` and `--missing` on a set in a temporary folder,
//! with the placeholder backend or art that comes at once (failing for
//! one card): which cards, the saved card filter, `--use`, `--dry-run`,
//! an unknown style and the retry command.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::*;
use crate::art::placeholder::PlaceholderBackend;

/// Art that comes at once: a small image for every card but `fails`.
struct ReadyArt {
    fails: &'static str,
}

impl ArtBackend for ReadyArt {
    fn name(&self) -> &str {
        "Ready art"
    }

    fn generate(
        &self,
        request: crate::art::ArtRequest,
    ) -> futures::future::BoxFuture<'static, anyhow::Result<crate::art::Generated>> {
        let result = if request.seed == self.fails {
            Err(anyhow::anyhow!("no luck"))
        } else {
            let mut bytes = Vec::new();
            image::RgbImage::new(40, 30)
                .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
                .map(|()| crate::art::Generated::from(vec![crate::art::GeneratedImage { bytes }]))
                .map_err(anyhow::Error::from)
        };
        Box::pin(futures::future::ready(result))
    }
}

const ALPHA: &str = "name = \"alpha\"\nmana_cost = \"{W}\"\ntype_line = \"Creature\"\nart_prompt = \"A knight.\"\nart = \"card art/alpha.png\"\n";
const BETA: &str = "name = \"beta\"\nmana_cost = \"{1}{W}\"\ntype_line = \"Instant\"\n";
const GAMMA: &str = "name = \"gamma\"\nmana_cost = \"{U}\"\ntype_line = \"Sorcery\"\n";

/// A set of alpha (white, with real art), beta (white, no art), gamma
/// (blue, no art) and a token with a finished `card_image`, never drawn.
fn set() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::create_dir_all(root.join("card art")).unwrap();
    image::RgbImage::new(64, 48).save(root.join("card art/alpha.png")).unwrap();
    image::RgbImage::new(63, 88).save(root.join("card art/token-card.png")).unwrap();
    for (file, text) in [("alpha", ALPHA), ("beta", BETA), ("gamma", GAMMA)] {
        std::fs::write(root.join("card").join(format!("{file}.toml")), text).unwrap();
    }
    std::fs::write(root.join("card/token.toml"), "name = \"token\"\ncard_image = \"card art/token-card.png\"\n")
        .unwrap();
    dir
}

/// The set's card filter, as the Filters tab keeps it.
fn save_filter(root: &Path, toml: &str) {
    std::fs::create_dir_all(root.join(".mtg")).unwrap();
    std::fs::write(root.join(".mtg/session.toml"), toml).unwrap();
}

/// `--all --style <the default style>` on `root` (or `--missing` without
/// a style), two at a time.
fn batch_args(root: &Path, style: Option<&str>) -> BatchArgs {
    BatchArgs {
        root: root.to_path_buf(),
        style: style.map(String::from),
        use_now: false,
        filtered: false,
        only: Vec::new(),
        dry_run: false,
        parallel: 2,
        parallel_given: false,
    }
}

fn style_args(root: &Path) -> BatchArgs {
    batch_args(root, Some(card::art_styles::DEFAULT_ID))
}

fn names(selection: &Selection) -> Vec<String> {
    let mut names: Vec<String> = selection.items.iter().map(|item| item.name.clone()).collect();
    names.sort();
    names
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| arg.to_string()).collect()
}

/// Every file under `root` and its bytes.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                files.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    files
}

fn read_card(root: &Path, name: &str) -> Card {
    Card::from_toml(&std::fs::read_to_string(root.join(format!("card/{name}.toml"))).unwrap()).unwrap()
}

/// The art the card `name` shows.
fn shown_art(root: &Path, name: &str) -> Option<String> {
    art_versions::primary_art(root, &read_card(root, name))
}

/// Each card's result: the art written, or the error.
fn results(batch: &Batch) -> BTreeMap<String, Result<String, String>> {
    batch
        .items
        .iter()
        .map(|item| {
            let result = match &item.status {
                Status::Done(art) => Ok(art.clone()),
                Status::Failed(err) => Err(err.clone()),
                other => Err(format!("{other:?}")),
            };
            (item.name.clone(), result)
        })
        .collect()
}

/// A backend that draws at most 3 at once, as Codex does.
struct ThreeAtOnce;

impl ArtBackend for ThreeAtOnce {
    fn name(&self) -> &str {
        "Codex (ChatGPT)"
    }

    fn max_parallel(&self) -> usize {
        3
    }

    fn generate(
        &self,
        request: crate::art::ArtRequest,
    ) -> futures::future::BoxFuture<'static, anyhow::Result<crate::art::Generated>> {
        ReadyArt { fails: "" }.generate(request)
    }
}

#[test]
fn parallel_past_codexs_three_is_held_to_three_with_a_note() {
    let asked = BatchArgs::parse(&strings(&["set", "--missing", "--parallel", "6"])).unwrap();
    let mut args = asked.clone();
    assert_eq!(
        fit_parallel(&mut args, &ThreeAtOnce).as_deref(),
        Some("--parallel 6: Codex draws at most 3 at once; using 3")
    );
    assert_eq!(args.parallel, 3);
    // Other backends draw up to 8; 3 or fewer is as asked.
    let mut args = asked.clone();
    assert_eq!(fit_parallel(&mut args, &PlaceholderBackend), None);
    assert_eq!(args.parallel, 6);
    let mut args = BatchArgs::parse(&strings(&["set", "--missing", "--parallel", "2"])).unwrap();
    assert_eq!((fit_parallel(&mut args, &ThreeAtOnce), args.parallel), (None, 2));
    // The setting's number is held quietly.
    let mut args = BatchArgs { parallel: 6, parallel_given: false, ..asked };
    assert_eq!((fit_parallel(&mut args, &ThreeAtOnce), args.parallel), (None, 3));
}

#[test]
fn parses_the_style_batch_and_its_flags() {
    let parsed = BatchArgs::parse(&strings(&[
        "set",
        "--all",
        "--style",
        "whitewash-and-moonlight-v2",
        "--use",
        "--filtered",
        "--only",
        "card/a.toml, card/b.toml",
        "--parallel",
        "3",
        "--dry-run",
    ]))
    .unwrap();
    let expected = BatchArgs {
        root: PathBuf::from("set"),
        style: Some("whitewash-and-moonlight-v2".into()),
        use_now: true,
        filtered: true,
        only: strings(&["card/a.toml", "card/b.toml"]),
        dry_run: true,
        parallel: 3,
        parallel_given: true,
    };
    assert_eq!(parsed, expected);
    let error = |args: &[&str]| format!("{:#}", BatchArgs::parse(&strings(args)).unwrap_err());
    assert!(error(&["set", "--all"]).contains("--all takes --style"));
    assert!(error(&["set", "--all", "--style", "--use"]).contains("--style takes a style id"));
    assert!(error(&["set", "--missing", "--use"]).contains("go with --all"));
    assert!(error(&["set", "--missing", "--filtered"]).contains("go with --all"));
    assert!(error(&["set", "--missing", "--all", "--style", "x"]).contains("pick one"));
    assert!(error(&["set", "--all", "--style", "x", "--parallel", "9"]).contains("--parallel is 1 to 8"));
    assert!(error(&["--all", "--style", "x"]).contains("usage"));
    // --missing takes --only too.
    let missing = BatchArgs::parse(&strings(&["set", "--missing", "--only", "card/a.toml"])).unwrap();
    assert_eq!((missing.style, missing.only), (None, strings(&["card/a.toml"])));
}

#[test]
fn the_style_batch_takes_every_card_face_or_those_the_saved_filter_shows() {
    let dir = set();
    let root = dir.path();
    let mut args = style_args(root);
    // No filter saved: every card that wants art, with art or without;
    // the token's finished image is left out.
    let all = select(&args).unwrap();
    assert_eq!(names(&all), ["alpha", "beta", "gamma"]);
    assert_eq!(all.filter.as_deref(), Some("no filter: all 3 cards"));
    args.filtered = true;
    let none_saved = select(&args).unwrap();
    assert_eq!(names(&none_saved), ["alpha", "beta", "gamma"]);
    assert_eq!(none_saved.filter.as_deref(), Some("the set has no filter: all 3 cards"));

    // The Filters tab's white: --filtered draws only what it shows.
    save_filter(root, "[filter]\ncolors = \"W\"\n");
    let filtered = select(&args).unwrap();
    assert_eq!(names(&filtered), ["alpha", "beta"]);
    assert_eq!(filtered.filter.as_deref(), Some("filter applied: 2 of 3 cards"));
    args.filtered = false;
    let unfiltered = select(&args).unwrap();
    assert_eq!(names(&unfiltered), ["alpha", "beta", "gamma"]);
    assert_eq!(unfiltered.filter.as_deref(), Some("filter not applied: all 3 cards (--filtered: 2)"));

    // --only keeps the files it names, by path in the set or file name.
    args.filtered = true;
    args.only = strings(&["card/beta.toml"]);
    assert_eq!(names(&select(&args).unwrap()), ["beta"]);
    args.only = strings(&["alpha.toml", &root.join("card/beta.toml").display().to_string()]);
    assert_eq!(names(&select(&args).unwrap()), ["alpha", "beta"]);
    // Gamma is hidden by the filter: not one of the cards to draw.
    args.only = strings(&["card/gamma.toml"]);
    assert!(format!("{:#}", select(&args).err().unwrap()).contains("card/gamma.toml isn't one of the cards"));

    // --missing: the cards without art, whatever the filter.
    let missing = select(&batch_args(root, None)).unwrap();
    assert_eq!((names(&missing), missing.filter), (strings(&["beta", "gamma"]), None));
}

#[test]
fn a_dry_run_lists_the_cards_and_writes_nothing() {
    let dir = set();
    let root = dir.path();
    save_filter(root, "[filter]\ncolors = \"W\"\n");
    let before = snapshot(root);
    let args = BatchArgs { dry_run: true, use_now: true, filtered: true, ..style_args(root) };
    let backend: Arc<dyn ArtBackend> = Arc::new(PlaceholderBackend);
    assert!(draw_batch(&args, backend.clone()).unwrap().is_none());
    assert_eq!(snapshot(root), before);
    let line = header(&args, &select(&args).unwrap(), backend.as_ref());
    assert_eq!(
        line,
        "2 cards in classic-painterly; would draw one image each with Placeholder (no AI), 2 at a time, about 1–2 s; \
         each becomes its card's art (--use); filter applied: 2 of 3 cards"
    );
    let only = BatchArgs { only: strings(&["card/beta.toml"]), ..args };
    let line = header(&only, &select(&only).unwrap(), backend.as_ref());
    assert!(line.ends_with("filter applied: 2 of 3 cards; 1 of them named by --only"), "{line}");
}

#[test]
fn an_unknown_style_is_an_error_that_names_the_styles() {
    let dir = set();
    let root = dir.path();
    let before = snapshot(root);
    let args = BatchArgs { dry_run: true, ..batch_args(root, Some("no-such-style")) };
    let err = format!("{:#}", draw_batch(&args, Arc::new(PlaceholderBackend)).err().unwrap());
    assert!(err.starts_with("no art style no-such-style in the set or built in"), "{err}");
    assert!(err.contains(card::art_styles::DEFAULT_ID), "{err}");
    let real = BatchArgs { dry_run: false, ..args };
    assert!(draw_batch(&real, Arc::new(PlaceholderBackend)).is_err());
    assert_eq!(snapshot(root), before);
}

#[test]
fn use_makes_each_image_the_cards_art_and_a_failed_card_keeps_its_own() {
    let dir = set();
    let root = dir.path();
    let args = BatchArgs { use_now: true, ..style_args(root) };
    let batch = draw_batch(&args, Arc::new(ReadyArt { fails: "beta" })).unwrap().expect("the batch");
    let results = results(&batch);
    let (alpha, gamma) = (results["alpha"].clone().unwrap(), results["gamma"].clone().unwrap());
    assert_eq!(results["beta"], Err("no luck".into()));
    assert_eq!(batch.counts().done, 2);
    // Over real art too: alpha shows its new version, written beside the old.
    assert_ne!(alpha, "card art/alpha.png");
    assert!(root.join(&alpha).is_file() && root.join("card art/alpha.png").is_file());
    assert_eq!(shown_art(root, "alpha").as_deref(), Some(alpha.as_str()));
    assert_eq!(read_card(root, "alpha").art.as_deref(), Some(alpha.as_str()));
    assert_eq!(shown_art(root, "gamma").as_deref(), Some(gamma.as_str()));
    // The failed card is as it was.
    assert_eq!(std::fs::read_to_string(root.join("card/beta.toml")).unwrap(), BETA);
    assert_eq!(shown_art(root, "beta"), None);
    // The command to draw it again, and only it.
    let retry = retry_command(&args, &batch).expect("a retry command");
    let root_word = shell_quoted(&root.display().to_string());
    let tail =
        format!("generate-art {root_word} --all --style classic-painterly --use --parallel 2 --only card/beta.toml");
    assert!(retry.ends_with(&tail), "{retry}");
}

#[test]
fn without_use_a_style_batch_only_adds_versions() {
    let dir = set();
    let root = dir.path();
    let batch = draw_batch(&style_args(root), Arc::new(PlaceholderBackend)).unwrap().expect("the batch");
    assert_eq!(batch.counts().done, 3, "{:?}", results(&batch));
    for art in results(&batch).values() {
        assert!(root.join(art.as_ref().unwrap()).is_file());
    }
    assert!(retry_command(&style_args(root), &batch).is_none());
    // Every card file is as it was: alpha shows its old art still.
    for (name, text) in [("alpha", ALPHA), ("beta", BETA), ("gamma", GAMMA)] {
        assert_eq!(std::fs::read_to_string(root.join(format!("card/{name}.toml"))).unwrap(), text, "{name}");
    }
    assert_eq!(shown_art(root, "alpha").as_deref(), Some("card art/alpha.png"));
}

#[test]
fn missing_art_still_becomes_each_cards_art() {
    let dir = set();
    let root = dir.path();
    let batch = draw_batch(&batch_args(root, None), Arc::new(ReadyArt { fails: "" })).unwrap().expect("the batch");
    let results = results(&batch);
    assert_eq!(results.keys().collect::<Vec<_>>(), ["beta", "gamma"]);
    for name in ["beta", "gamma"] {
        assert_eq!(shown_art(root, name), results[name].clone().ok(), "{name}");
    }
    assert_eq!(std::fs::read_to_string(root.join("card/alpha.toml")).unwrap(), ALPHA);
}

#[test]
fn the_batch_is_one_history_step_by_the_clis_user_and_the_image_backend() {
    let dir = set();
    let root = dir.path();
    draw_batch(&batch_args(root, None), Arc::new(ReadyArt { fails: "" })).unwrap().expect("the batch");
    let history = card::history::History::open(root).unwrap();
    let log = history.log(0, 5).unwrap();
    assert_eq!(log.len(), 1, "only what it wrote: {log:?}");
    let commit = &log[0];
    assert_eq!(commit.entry.message, "Generate art for 2 cards");
    let files: Vec<&str> = commit.files.iter().map(|(_, file)| file.as_str()).collect();
    assert_eq!(files, ["card art/beta.png", "card art/gamma.png", "card/beta.toml", "card/gamma.toml"]);
    let card::news::Who::ViaAgent { by, mark } = &commit.entry.who else { panic!("{:?}", commit.entry.who) };
    assert_eq!(**by, card::news::Who::You);
    assert_eq!(mark.ai(), "Ready art");
    assert_eq!(mark.requested_by, crate::attribution::cli_requester(root));
    assert_eq!(commit.entry.who.label(), "You via Agent (Ready art)");
}

#[test]
fn the_retry_command_quotes_what_a_shell_would_split() {
    assert_eq!(shell_quoted("card/beta.toml,card/x-2.toml"), "card/beta.toml,card/x-2.toml");
    assert_eq!(shell_quoted("/sets/My Set"), "'/sets/My Set'");
    assert_eq!(shell_quoted("it's"), r"'it'\''s'");
    assert_eq!(shell_quoted(""), "''");
}

/// Art that comes at once, keeping the prompts it was asked for.
#[derive(Default)]
struct Recording {
    prompts: std::sync::Mutex<Vec<String>>,
}

impl ArtBackend for Recording {
    fn name(&self) -> &str {
        "Recording"
    }

    fn generate(
        &self,
        request: crate::art::ArtRequest,
    ) -> futures::future::BoxFuture<'static, anyhow::Result<crate::art::Generated>> {
        self.prompts.lock().unwrap().extend(request.prompts.clone());
        ReadyArt { fails: "" }.generate(request)
    }
}

const TWO_PROMPTS: &str = "name = \"delta\"\ntype_line = \"Creature\"\n\
     art_prompt = [\"A knight holds the gate\", \"The gate from above\"]\n";

#[test]
fn prompt_n_draws_that_art_prompt_and_the_first_by_default() {
    let dir = set();
    let root = dir.path();
    std::fs::write(root.join("card/delta.toml"), TWO_PROMPTS).unwrap();
    let root_arg = root.to_string_lossy().into_owned(); // slash-ok: a real path, as a shell would pass it
    let single = |extra: &[&str]| {
        let mut args = vec![root_arg.clone(), "delta.toml".to_string()];
        args.extend(strings(extra));
        Single::parse(&args).unwrap()
    };
    assert_eq!(single(&[]).prompt, 0);
    let second = single(&["--prompt", "2", "--print-prompt"]);
    assert_eq!((second.prompt, second.print_prompt), (1, true));
    let (card, which) = second.face(&second.path()).unwrap();
    assert_eq!(which.as_deref(), Some("prompt 2"));
    let set = card::project::load_set(root).unwrap_or_default();
    let request = crate::art::prompt::request_in(&card, &set, root, None, 1);
    assert!(request.prompts[0].starts_with("The gate from above. "), "{}", request.prompts[0]);
    let (first, which) = single(&[]).face(&single(&[]).path()).unwrap();
    assert_eq!((first.default_art_prompt(), which.as_deref()), (Some("A knight holds the gate"), Some("prompt 1")));
    // No third prompt; a number is needed.
    let third = single(&["--prompt", "3"]);
    let err = third.face(&third.path()).unwrap_err().to_string();
    assert_eq!(err, "--prompt 3: delta has 2 art prompts");
    assert!(Single::parse(&strings(&[&root_arg, "delta.toml", "--prompt", "0"])).is_err());
}

#[test]
fn a_batch_draws_each_cards_first_art_prompt() {
    let dir = set();
    let root = dir.path().to_path_buf();
    std::fs::write(root.join("card/delta.toml"), TWO_PROMPTS).unwrap();
    let backend = Arc::new(Recording::default());
    let face = Face { root: root.clone(), path: root.join("card/delta.toml"), face: 0 };
    let drawn = futures::executor::block_on(draw(backend.clone(), Default::default(), face, None, Adopt::Always));
    assert!(drawn.is_ok(), "{drawn:?}");
    let prompts = backend.prompts.lock().unwrap().clone();
    assert!(prompts.len() == 1 && prompts[0].starts_with("A knight holds the gate. "), "{prompts:?}");
    assert!(!prompts[0].contains("from above"), "{prompts:?}");
}

#[test]
fn parses_one_cards_flags() {
    let parsed =
        Single::parse(&strings(&["set", "--face", "2", "card/a.toml", "3", "--style", "ink", "--print-prompt"]));
    let expected = Single {
        root: PathBuf::from("set"),
        card: "card/a.toml".into(),
        face: 1,
        prompt: 0,
        style: Some("ink".into()),
        n: 3,
        print_prompt: true,
    };
    assert_eq!(parsed.unwrap(), expected);
    let err = |args: &[&str]| format!("{:#}", Single::parse(&strings(args)).unwrap_err());
    assert_eq!(err(&["set", "a.toml", "--face", "0"]), "--face takes a face number, 1 for the front");
    assert_eq!(err(&["set", "a.toml", "--prompt"]), "--prompt takes an art prompt's number, 1 for the first");
    assert_eq!(err(&["set", "a.toml", "--style"]), "--style takes a style id");
    assert_eq!(err(&["set", "a.toml", "5"]), "n is 1 to 4");
    assert!(err(&["set"]).starts_with("usage: "));
}
