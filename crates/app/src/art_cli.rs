//! `mtg-ai-set-creator generate-art`: new versions of cards' art from the
//! art backend the app would pick (`MTG_ART`; `docs/art.md`), without a
//! window. The images are written as the next free `card art/<card>-<n>.png`.
//!
//! - `generate-art <set-dir> <card.toml> [n] [--face 2]`: `n` images of
//!   one card, which keeps its art (`--face 2`: of its second face, a back
//!   or a split card's right half, named after that face; `--style <id>`:
//!   in that art style for this run, `docs/art-styles.md`; `--prompt 2`:
//!   from the face's second art prompt, `card::art_prompts`, the first by
//!   default);
//! - `generate-art <set-dir> --missing [--dry-run] [--parallel N]`: one
//!   image for every card without art (`card::art_missing`), `N` at a time
//!   ([`crate::art::batch`]); each new image becomes its card's art;
//! - `generate-art <set-dir> --all --style <id> [--use] [--filtered]`: the
//!   app's "Draw All Art in a Style…", one image of every card face that
//!   wants art of its own, with art or without
//!   ([`card::art_missing::all_art_faces`]), in the style; `--filtered`
//!   keeps the cards the set's card filter shows (`[filter]` in
//!   `.mtg/session.toml`), as the app's dialog does
//!   ([`batch::style_batch_faces`]). Each image is a new version only, or
//!   with `--use` the card's art too, as "Use the new art right away"
//!   makes it ([`batch::Adopt`]).
//!
//! Both batches take `--only <card files>` (comma-separated) and, when
//! cards fail, end with the command that draws just those again.
//!
//! What it writes is one commit in the set's history, as the app's art
//! is: an agent change asked for by the CLI's user, with the image
//! backend and model ([`record`], `crate::attribution`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use card::art_missing::{self, MissingArt};
use card::{Card, art_versions, project};

use crate::art::batch::{self, Adopt, Batch, BatchItem, Progress, Status};
use crate::art::{ArtBackend, write_art};

pub const USAGE: &str = "generate-art <set-dir> <card.toml> [n] [--face N] [--prompt N] [--style ID] [--print-prompt] | generate-art <set-dir> --missing [--dry-run] [--parallel N] [--only FILES] | generate-art <set-dir> --all --style ID [--use] [--filtered] [--only FILES] [--parallel N] [--dry-run]";

/// How often a batch looks for a stalled run, to say when one begins.
const STALL_TICK: Duration = Duration::from_secs(1);

/// Runs the subcommand with the arguments after `generate-art`, and exits
/// on failure.
pub fn run(args: &[String]) {
    let batch = args.iter().any(|arg| arg == "--missing" || arg == "--all");
    let result = if batch { run_batch(args) } else { try_run(args) };
    if let Err(err) = result {
        eprintln!("generate-art: {err:#}");
        std::process::exit(1);
    }
}

/// One card's `generate-art`, its flags read.
#[derive(Debug, PartialEq)]
struct Single {
    root: PathBuf,
    /// The card file as given: a path, an id or a file in the card folder.
    card: String,
    /// The face, 0 the front.
    face: usize,
    /// The face's art prompt, 0 the first.
    prompt: usize,
    style: Option<String>,
    n: u32,
    print_prompt: bool,
}

/// `--flag N` (1 or more) taken out of `args`, as an index from 0.
fn take_number(args: &mut Vec<String>, flag: &str, what: &str) -> anyhow::Result<usize> {
    let Some(at) = args.iter().position(|arg| arg == flag) else { return Ok(0) };
    let n = args.get(at + 1).and_then(|n| n.parse::<usize>().ok()).filter(|n| *n >= 1);
    let n = n.ok_or_else(|| anyhow::anyhow!("{flag} takes {what}"))?;
    args.drain(at..at + 2);
    Ok(n - 1)
}

impl Single {
    fn parse(args: &[String]) -> anyhow::Result<Single> {
        let mut args = args.to_vec();
        let print_prompt = args.iter().any(|arg| arg == "--print-prompt");
        args.retain(|arg| arg != "--print-prompt");
        let style = match args.iter().position(|arg| arg == "--style") {
            Some(at) => {
                let id = args.get(at + 1).cloned().ok_or_else(|| anyhow::anyhow!("--style takes a style id"))?;
                args.drain(at..at + 2);
                Some(id)
            }
            None => None,
        };
        let face = take_number(&mut args, "--face", "a face number, 1 for the front")?;
        let prompt = take_number(&mut args, "--prompt", "an art prompt's number, 1 for the first")?;
        let [root, card, rest @ ..] = args.as_slice() else {
            anyhow::bail!("usage: mtg-ai-set-creator {USAGE}");
        };
        let n: u32 = match rest {
            [] => 1,
            [n] => n.parse().ok().filter(|n| (1..=4).contains(n)).ok_or_else(|| anyhow::anyhow!("n is 1 to 4"))?,
            _ => anyhow::bail!("usage: mtg-ai-set-creator {USAGE}"),
        };
        Ok(Single { root: PathBuf::from(root), card: card.clone(), face, prompt, style, n, print_prompt })
    }

    /// The card file.
    fn path(&self) -> PathBuf {
        Some(PathBuf::from(&self.card))
            .filter(|path| path.is_file())
            .or_else(|| card::card_ids::card_path(&self.root, &self.card))
            .unwrap_or_else(|| card::folders::cards_dir(&self.root).join(&self.card))
    }

    /// The face to draw, with only the art prompt picked; "prompt 2" when
    /// it has several, for the history.
    fn face(&self, path: &Path) -> anyhow::Result<(Card, Option<String>)> {
        let whole = Card::from_toml(&std::fs::read_to_string(path)?)?;
        let face =
            whole.face(self.face).ok_or_else(|| anyhow::anyhow!("{} has {} faces", whole.name, whole.face_count()))?;
        let count = face.art_prompt.as_ref().map_or(0, |prompts| prompts.count());
        let which = face.art_prompt.as_ref().and_then(|prompts| prompts.which(self.prompt));
        let card = face.with_art_prompt(self.prompt).ok_or_else(|| {
            anyhow::anyhow!("--prompt {}: {} has {count} art prompt{}", self.prompt + 1, face.name, plural(count))
        })?;
        Ok((card, which))
    }
}

fn try_run(args: &[String]) -> anyhow::Result<()> {
    let single = Single::parse(args)?;
    if !single.print_prompt {
        crate::set_lock::warn_if_open(&single.root);
    }
    let (root, n) = (single.root.clone(), single.n);
    let path = single.path();
    let (card, which) = single.face(&path)?;
    let set = project::load_set(&root)?;
    let style = single.style.clone();
    if let Some(id) = &style {
        check_style(&root, id)?;
    }
    let request = crate::art::prompt::request_in(&card, &set, &root, style.as_deref(), n);
    if single.print_prompt {
        for prompt in &request.prompts {
            println!("{prompt}");
        }
        for reference in &request.references {
            println!("reference: {}", reference.display()); // slash-ok: a real path, shown as is
        }
        return Ok(());
    }
    let backend = crate::art::choose_backend();
    if let Some(missing) = crate::art::missing_image_generation(backend.as_ref()).filter(|_| !cfg!(test)) {
        anyhow::bail!(missing);
    }
    let style = crate::art::prompt::resolve(&root, &card, &set, style.as_deref());
    eprintln!(
        "{} image{} of {} in {} with {}",
        n,
        if n == 1 { "" } else { "s" },
        card.name,
        style.id().unwrap_or("the set's art_style text"),
        backend.name()
    );
    if !request.references.is_empty() && !backend.takes_references() {
        eprintln!("{} draws from the prompt alone: the style's reference images are left out", backend.name());
    }
    let started = Instant::now();
    let generated = futures::executor::block_on(backend.generate(request))?;
    let base = art_versions::version_base_at(&root, &card, Some(&path));
    let first = art_versions::next_card_version_at(&root, &card, Some(&path));
    let mut written = Vec::new();
    for (number, image) in (first..).zip(&generated.images) {
        let target = write_art(&root, &art_versions::numbered_path(&base, number, "png"), &image.bytes)?;
        println!("{target}");
        written.push(target);
    }
    let file = card::paths::rel(&root, &path);
    let from = which.map(|which| format!(" ({which})")).unwrap_or_default();
    let message = card::history::describe(&format!("Generate art for {file}{from}:"), &written);
    record(&root, backend.as_ref(), &message, &written);
    eprintln!("{} in {:.1} s", generated.images.len(), started.elapsed().as_secs_f32());
    if let Some(failures) = generated.failures() {
        eprintln!("{failures}");
    }
    Ok(())
}

/// An error unless the set has (or the app builds in) the art style `id`,
/// naming the styles it has.
fn check_style(root: &Path, id: &str) -> anyhow::Result<()> {
    if card::art_styles::find(root, id).is_some() {
        return Ok(());
    }
    let ids: Vec<String> = card::art_styles::list(root).into_iter().map(|entry| entry.id).collect();
    anyhow::bail!("no art style {id} in the set or built in; the styles are {}", ids.join(", "))
}

/// What `--missing` or `--all` was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
struct BatchArgs {
    root: PathBuf,
    /// `--all --style ID`: every card face, in this style; `None` for
    /// `--missing`.
    style: Option<String>,
    /// `--use`: each image becomes its card's art, shown and printed.
    use_now: bool,
    /// `--filtered`: only the cards the set's card filter shows.
    filtered: bool,
    /// `--only a.toml,b.toml`: only these card files.
    only: Vec<String>,
    dry_run: bool,
    parallel: usize,
    /// Whether `--parallel` said it (else it is the setting's).
    parallel_given: bool,
}

impl BatchArgs {
    fn parse(args: &[String]) -> anyhow::Result<BatchArgs> {
        let usage = || anyhow::anyhow!("usage: mtg-ai-set-creator {USAGE}");
        let (mut root, mut all, mut missing) = (None, false, false);
        let mut parsed = BatchArgs {
            root: PathBuf::new(),
            style: None,
            use_now: false,
            filtered: false,
            only: Vec::new(),
            dry_run: false,
            parallel: batch::parallel_from_settings(),
            parallel_given: false,
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--missing" => missing = true,
                "--all" => all = true,
                "--dry-run" => parsed.dry_run = true,
                "--use" => parsed.use_now = true,
                "--filtered" => parsed.filtered = true,
                "--style" => {
                    let id = args.next().filter(|id| !id.starts_with("--"));
                    parsed.style = Some(id.cloned().ok_or_else(|| anyhow::anyhow!("--style takes a style id"))?);
                }
                "--only" => {
                    let files =
                        args.next().ok_or_else(|| anyhow::anyhow!("--only takes card files, comma-separated"))?;
                    parsed.only.extend(files.split(',').map(str::trim).filter(|f| !f.is_empty()).map(String::from));
                }
                "--parallel" => {
                    parsed.parallel = args
                        .next()
                        .and_then(|n| n.parse().ok())
                        .filter(|n| (1..=batch::MAX_PARALLEL).contains(n))
                        .ok_or_else(|| anyhow::anyhow!("--parallel is 1 to {}", batch::MAX_PARALLEL))?;
                    parsed.parallel_given = true;
                }
                other if root.is_none() && !other.starts_with("--") => root = Some(PathBuf::from(other)),
                _ => return Err(usage()),
            }
        }
        parsed.root = root.ok_or_else(usage)?;
        anyhow::ensure!(!(all && missing), "--missing and --all are two batches: pick one");
        if all {
            anyhow::ensure!(parsed.style.is_some(), "--all takes --style ID, the art style to draw in");
        } else {
            anyhow::ensure!(
                parsed.style.is_none() && !parsed.use_now && !parsed.filtered,
                "--style, --use and --filtered go with --all (--missing draws in each card's style and uses each image)"
            );
        }
        Ok(parsed)
    }
}

/// Holds `args.parallel` to the most `backend` draws at once (Codex: 3);
/// when `--parallel` asked for more, the note that says so ("--parallel
/// 6: Codex draws at most 3 at once; using 3"). The setting's number is
/// held quietly: the header says how many at a time.
fn fit_parallel(args: &mut BatchArgs, backend: &dyn ArtBackend) -> Option<String> {
    let most = backend.max_parallel();
    if args.parallel <= most {
        return None;
    }
    let asked = std::mem::replace(&mut args.parallel, most);
    let name = batch::short_name(backend.name());
    args.parallel_given.then(|| format!("--parallel {asked}: {name} draws at most {most} at once; using {most}"))
}

/// The cards a batch draws, and for `--all` what the card filter did.
struct Selection {
    items: Vec<MissingArt>,
    /// "filter applied: 50 of 386 cards"; none for `--missing`.
    filter: Option<String>,
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// `--missing`: the card faces without art; `--all`: every card face that
/// wants art, those the set's card filter shows with `--filtered`; then
/// those `--only` names.
fn select(args: &BatchArgs) -> anyhow::Result<Selection> {
    let root = &args.root;
    let (items, filter) = if args.style.is_none() {
        (art_missing::cards_without_art(root), None)
    } else {
        let all = art_missing::all_art_faces(root);
        let total = all.len();
        let saved = crate::workspace::load_card_filter(root);
        let active = !saved.active_groups().is_empty();
        let hidden = if active { crate::workspace::hidden_card_files(root, &saved) } else { HashSet::new() };
        let (shown, _) = batch::style_batch_faces(all.clone(), &hidden);
        let note = match (args.filtered, active) {
            (true, true) => format!("filter applied: {} of {total} card{}", shown.len(), plural(total)),
            (true, false) => format!("the set has no filter: all {total} card{}", plural(total)),
            (false, true) => {
                format!("filter not applied: all {total} card{} (--filtered: {})", plural(total), shown.len())
            }
            (false, false) => format!("no filter: all {total} card{}", plural(total)),
        };
        (if args.filtered { shown } else { all }, Some(note))
    };
    Ok(Selection { items: keep_only(root, items, &args.only)?, filter })
}

/// Of `items`, those of the card files `only` names (relative to the set
/// as the batch prints them, absolute, or a file name); all of them when
/// it names none. A name that matches none is an error.
fn keep_only(root: &Path, items: Vec<MissingArt>, only: &[String]) -> anyhow::Result<Vec<MissingArt>> {
    if only.is_empty() {
        return Ok(items);
    }
    let named = |item: &MissingArt, name: &str| {
        let name = Path::new(name);
        item.path == root.join(name) || item.path == name || item.path.file_name() == Some(name.as_os_str())
    };
    if let Some(name) = only.iter().find(|name| !items.iter().any(|item| named(item, name))) {
        anyhow::bail!("--only: {name} isn't one of the cards to draw (a card file, as `card/x.toml`)");
    }
    Ok(items.into_iter().filter(|item| only.iter().any(|name| named(item, name))).collect())
}

/// The line before a batch draws: the cards, the backend, how many at
/// once and the estimate; for `--all` the style, whether the cards use
/// their images and what the filter did.
fn header(args: &BatchArgs, selection: &Selection, backend: &dyn ArtBackend) -> String {
    let n = selection.items.len();
    let estimate = batch::describe_estimate(backend, n, args.parallel);
    let draw = if args.dry_run { "would draw one image each" } else { "drawing one image each" };
    let (name, parallel) = (crate::art::model_line::for_backend(backend), args.parallel);
    match &args.style {
        None => format!("{n} card{} without art; {draw} with {name}, {parallel} at a time, {estimate}", plural(n)),
        Some(style) => {
            let uses = if args.use_now { "each becomes its card's art (--use)" } else { "new versions only" };
            let filter = selection.filter.as_deref().unwrap_or_default();
            let only = if args.only.is_empty() { String::new() } else { format!("; {n} of them named by --only") };
            format!(
                "{n} card{} in {style}; {draw} with {name}, {parallel} at a time, {estimate}; {uses}; {filter}{only}",
                plural(n)
            )
        }
    }
}

/// `--missing` or `--all`, with the backend the app would pick; exits 1
/// when any card failed.
fn run_batch(args: &[String]) -> anyhow::Result<()> {
    let args = BatchArgs::parse(args)?;
    let backend = crate::art::choose_backend();
    if let Some(missing) = crate::art::missing_image_generation(backend.as_ref()).filter(|_| !args.dry_run) {
        anyhow::bail!(missing);
    }
    let Some(batch) = draw_batch(&args, backend)? else { return Ok(()) };
    let failed = batch.counts().failed;
    if failed > 0 {
        anyhow::bail!("{failed} card{} got no art", plural(failed));
    }
    Ok(())
}

/// Lists the batch's cards (stdout) and its header (stderr); unless
/// `--dry-run`, draws them with `backend`, printing each result as it
/// comes, and returns the batch as it ended.
fn draw_batch(args: &BatchArgs, backend: Arc<dyn ArtBackend>) -> anyhow::Result<Option<Batch>> {
    let mut args = args.clone();
    if let Some(note) = fit_parallel(&mut args, backend.as_ref()) {
        eprintln!("{note}");
    }
    let args = &args;
    let root = &args.root;
    let set = project::load_set(root)?;
    if let Some(id) = &args.style {
        check_style(root, id)?;
    }
    let selection = select(args)?;
    for item in &selection.items {
        let file = card::paths::rel(root, &item.path);
        let note =
            if item.has_prompt { "" } else { " (no art_prompt: drawn from its name, type line and flavor text)" };
        let face = if item.face > 0 { format!(" (face {})", item.face + 1) } else { String::new() };
        println!("{file}\t{}{face}{note}", item.name);
    }
    eprintln!("{}", header(args, &selection, backend.as_ref()));
    if backend.has_image_allowance() && selection.items.len() > batch::ALLOWANCE_NOTE_AFTER {
        eprintln!("{}", batch::ALLOWANCE_NOTE);
    }
    if args.dry_run || selection.items.is_empty() {
        return Ok(None);
    }
    crate::set_lock::warn_if_open(root);
    let references = args.style.as_deref().and_then(|id| card::art_styles::find(root, id));
    if references.is_some_and(|entry| !entry.reference_paths(root).is_empty()) && !backend.takes_references() {
        eprintln!("{} draws from the prompt alone: the style's reference images are left out", backend.name());
    }

    let started = Instant::now();
    let mut batch = Batch::new(selection.items, args.parallel).timed(backend.seconds_per_image());
    let total = batch.items.len();
    let adopt = Adopt::for_batch(args.style.is_some(), args.use_now);
    let job = |item: &BatchItem| {
        let face = Face { root: root.clone(), path: item.card.clone(), face: item.face };
        draw(backend.clone(), set.clone(), face, args.style.clone(), adopt)
    };
    let (name, allowance) = (backend.name().to_string(), backend.has_image_allowance());
    // While runs are stalled: when the one that has waited longest started.
    let mut stall: Option<Instant> = None;
    futures::executor::block_on(batch::run_all(&mut batch, job, Some(STALL_TICK), |batch, progress| {
        let now = Instant::now();
        let ix = match progress {
            Progress::Tick => {
                if stall.is_none()
                    && let Some((stalled, longest)) = batch.stalled_at(now)
                {
                    eprintln!("{}", batch::stall_line(stalled, longest, &name, allowance));
                    stall = Some(now - longest);
                }
                return;
            }
            Progress::Finished(ix) => ix,
        };
        let item = &batch.items[ix];
        let finished = total - batch.counts().pending - batch.counts().running;
        let left = batch.time_left_at(now).map_or_else(String::new, |left| format!(" · {left}"));
        match &item.status {
            Status::Done(art) => eprintln!("[{finished}/{total}] {}: {art}{left}", item.name),
            Status::Failed(err) => eprintln!("[{finished}/{total}] {} failed: {err}{left}", item.name),
            _ => {}
        }
        if let Some(since) = stall
            && batch.stalled_at(now).is_none()
        {
            eprintln!("{}", batch::stall_over_line(now - since, &name));
            stall = None;
        }
    }));
    eprintln!("{}", summary(&batch, started.elapsed()));
    // The images and the cards that took them, as one history step.
    let done: Vec<&BatchItem> = batch.items.iter().filter(|item| matches!(item.status, Status::Done(_))).collect();
    let mut files: Vec<String> = done.iter().map(|item| card::paths::rel(root, &item.card)).collect();
    files.extend(done.iter().filter_map(|item| match &item.status {
        Status::Done(art) => Some(art.clone()),
        _ => None,
    }));
    let message = format!("Generate art for {} card{}", done.len(), plural(done.len()));
    record(root, backend.as_ref(), &message, &files);
    // The pace, for the next estimate.
    crate::art::timing::record(backend.name(), batch.counts().done, args.parallel, started.elapsed());
    if let Some(command) = retry_command(args, &batch) {
        eprintln!("to draw the failed again:\n{command}");
    }
    Ok(Some(batch))
}

/// The batch's last line: "80 done, 0 failed in 2 h 31 min (about 5
/// images per 10 min)".
fn summary(batch: &Batch, took: Duration) -> String {
    let counts = batch.counts();
    let rate = batch::describe_rate(counts.done, took).map_or_else(String::new, |rate| format!(" ({rate})"));
    format!("{} done, {} failed in {}{rate}", counts.done, counts.failed, batch::describe_took(took))
}

/// The command that draws `batch`'s failed (and cancelled) cards again:
/// the same batch with `--only` their card files, and the art backend
/// setting when it names one. `None` when none failed.
fn retry_command(args: &BatchArgs, batch: &Batch) -> Option<String> {
    let mut files: Vec<String> = Vec::new();
    for item in batch.items.iter().filter(|item| matches!(item.status, Status::Failed(_) | Status::Cancelled)) {
        // With `/`, as `--only` takes them and the history names them.
        let file = card::paths::rel(&args.root, &item.card);
        if !files.contains(&file) {
            files.push(file);
        }
    }
    if files.is_empty() {
        return None;
    }
    let mut words = Vec::new();
    let backend = crate::settings::get(crate::settings::Key::ArtBackend).trim().to_lowercase();
    if !backend.is_empty() && backend != "auto" {
        words.push(format!("MTG_ART={backend}"));
    }
    // As it was run (`target/debug/mtg-ai-set-creator`, the `-cli.exe`).
    let program = std::env::args().next().filter(|program| {
        Path::new(program).file_stem().is_some_and(|stem| stem.to_string_lossy().starts_with("mtg-ai-set-creator"))
    });
    words.push(program.unwrap_or_else(|| "mtg-ai-set-creator".into()));
    words.extend(["generate-art".into(), args.root.display().to_string()]);
    match &args.style {
        Some(style) => {
            words.extend(["--all".into(), "--style".into(), style.clone()]);
            if args.use_now {
                words.push("--use".into());
            }
        }
        None => words.push("--missing".into()),
    }
    words.extend(["--parallel".into(), args.parallel.to_string(), "--only".into(), files.join(",")]);
    Some(words.iter().map(|word| shell_quoted(word)).collect::<Vec<_>>().join(" "))
}

/// `word` as a shell reads it back: as it is when it is plain, else in
/// single quotes.
fn shell_quoted(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./,=:@+%".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// A face of a card file in the set at `root`.
struct Face {
    root: PathBuf,
    path: PathBuf,
    face: usize,
}

/// Draws one image of `face` (in the art style `style`, else its own),
/// writes it as the face's next version and, as `adopt` says, makes it
/// the face's art (shown and printed); returns its path.
async fn draw(
    backend: Arc<dyn ArtBackend>,
    set: card::SetMeta,
    face: Face,
    style: Option<String>,
    adopt: Adopt,
) -> Result<String, String> {
    let Face { root, path, face } = face;
    let card = read_face(&path, face).map_err(|err| format!("{err:#}"))?;
    // As the app's jobs do: by the art it has before the image comes.
    let adopt = adopt.adopts_face(&root, &card);
    let request = crate::art::prompt::request_in(&card, &set, &root, style.as_deref(), 1);
    let generated = backend.generate(request).await.map_err(|err| format!("{err:#}"))?;
    let image = generated.images.first().ok_or("the art backend sent no images")?;
    write_version(&root, &path, face, &image.bytes, adopt).map_err(|err| format!("{err:#}"))
}

/// Commits `files` (relative to the set at `root`) to its history with
/// `message`, as an agent change the CLI's user asked `backend` for
/// ([`crate::attribution::cli_requester`]). A failure is only a warning:
/// the images are written.
fn record(root: &Path, backend: &dyn ArtBackend, message: &str, files: &[String]) {
    if files.is_empty() {
        return;
    }
    let mark = crate::attribution::art_mark(backend, &crate::attribution::cli_requester(root));
    let result =
        card::history::History::open(root).and_then(|history| history.commit_files_as(message, files, Some(&mark)));
    if let Err(err) = result {
        eprintln!("generate-art: the set's history didn't record it: {err:#}");
    }
}

/// Face `face` of the card at `path`, as a card of its own.
fn read_face(path: &Path, face: usize) -> anyhow::Result<Card> {
    let card = Card::from_toml(&std::fs::read_to_string(path)?)?;
    card.face(face).ok_or_else(|| anyhow::anyhow!("the card has no face {}", face + 1))
}

/// Writes `bytes` as the next version of face `face` of the card at
/// `path` (through a temporary file, as the app does, so its watcher never
/// sees half an image) and, with `adopt`, points the face at it
/// ([`batch::adopted_text`], written atomically).
fn write_version(root: &Path, path: &Path, face: usize, bytes: &[u8], adopt: bool) -> anyhow::Result<String> {
    let card = read_face(path, face)?;
    let number = art_versions::next_card_version_at(root, &card, Some(path));
    let target = art_versions::card_version_path_at(root, &card, number, Some(path));
    let target = write_art(root, &target, bytes)?;
    if adopt {
        let text = std::fs::read_to_string(path)?;
        project::atomic_write(path, &batch::adopted_text(root, &text, face, &target))?;
    }
    Ok(target)
}

#[cfg(test)]
#[path = "art_cli_tests.rs"]
mod tests;
