//! Art from the locally installed, signed-in OpenAI Codex CLI, with its
//! built-in image generation tool (the `image_generation` feature), so a
//! ChatGPT sign-in is enough and no API key is needed. One image per run,
//! each with its own prompt (its framing):
//!
//! ```sh
//! codex exec --json --skip-git-repo-check --ephemeral --sandbox read-only \
//!   -c approval_policy="never" <the agent's isolation> --enable image_generation \
//!   --disable shell_tool -c developer_instructions=… -C <empty temp dir> -
//! ```
//!
//! with the prompt on stdin. The run is isolated as the agent's
//! ([`crate::agent::codex_cli`]): no notify hook, MCP servers, plugins,
//! apps or hooks, and no shell either, in an empty temporary folder, so it
//! can't touch the set. `codex exec` reports no event for the image; Codex
//! saves it as `$CODEX_HOME/generated_images/<thread id>/*.png` (1536 ×
//! 1024 for a landscape prompt), where it is read, cover-cropped to the art
//! window's shape and the folder removed. A run takes about a minute;
//! Several images of a card run two at a time (the "images at once" setting, at most
//! [`CODEX_MAX_PARALLEL`] for all cards together, [`super::gate`]), keeping the images of those
//! that work.
//!
//! A long run is throttled, not broken: the ChatGPT account's image
//! allowance gives about 5 images per 10 minutes, and once it is spent a
//! run gets no error, it waits until the window opens again (up to about
//! 10 minutes). So only a run that goes past [`TIMEOUT`] (20 minutes, a
//! dead process) is stopped, and tried once more. The codex executable and art model
//! settings pick the executable and the model that calls the tool
//! (`MTG_CODEX_BIN`, `MTG_CODEX_ART_MODEL`; [`crate::settings`]); the
//! reasoning effort is the user's Codex config's, as it was.
//!
//! Agent first: while the agent answers, no new run starts ([`super::gate`]):
//! each run, a retry too, waits for its turn; runs going finish.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, anyhow, bail};
use futures::future::BoxFuture;
use futures::{FutureExt as _, StreamExt as _};
use serde_json::Value;

use super::gate::ArtGate;
use super::photo::PhotoFile;
use super::{ArtBackend, ArtRequest, Generated, GeneratedImage, process};
use crate::agent::codex_cli::{configured_mcp_servers, features_list, find_codex, isolation_args, known_features};

/// The most runs at once, for all cards and batches together
/// ([`super::gate`]): more only wait longer for the ChatGPT image
/// allowance (and once it is spent, each wait leaves more runs stalled).
pub const CODEX_MAX_PARALLEL: usize = 3;

/// How long one image may take before its run is stopped: far past the
/// longest wait for the image allowance, so only a dead run is stopped.
const TIMEOUT: Duration = Duration::from_secs(20 * 60);
/// The saved image's least height: twice the M15 art window (468 px at 1×).
const MIN_HEIGHT: u32 = 936;

/// Codex's instructions for an art run. AI prompt: codex-art
pub const INSTRUCTIONS: &str = "You generate card art for a card-design app. Call your image generation tool exactly once, \
     with the user's message as the image prompt, at the shape it asks for. Don't run commands, read or write files, \
     or use skills. Don't ask questions. When the image is done, answer with only: done";

/// Added to [`INSTRUCTIONS`] for Generate with Reference.
pub const IMAGE_INSTRUCTIONS: &str = ". Give the tool the attached images as its reference images, in their order. If \
     the image is refused, don't try another prompt: answer with the reason given, in a sentence or two, instead of \
     done.";

/// A run's developer instructions.
fn instructions(request: &ArtRequest) -> String {
    format!("{INSTRUCTIONS}{}", if request.images.is_empty() { "" } else { IMAGE_INSTRUCTIONS })
}

/// Turned off for art runs, besides what the agent's runs turn off: Codex
/// needs no shell to call the image tool.
const ALSO_DISABLED: [&str; 2] = ["shell_tool", "skill_search"];

pub struct CodexArtBackend {
    bin: PathBuf,
    model: Option<String>,
    name: String,
    /// Where each run waits while the agent answers.
    gate: Arc<ArtGate>,
}

impl CodexArtBackend {
    /// The backend, if `codex` is installed, signed in, and has image
    /// generation turned on.
    pub fn detect() -> Option<Self> {
        Self::detect_with_model(crate::settings::get_opt(crate::settings::Key::CodexArtModel))
    }

    pub(super) fn detect_with_model(model: Option<String>) -> Option<Self> {
        let bin = find_codex()?;
        if !image_generation_on(&bin) {
            return None;
        }
        let login = crate::find_bin::command(&bin)
            .args(["login", "status"])
            .stdin(Stdio::null())
            .output()
            .ok()
            .filter(|out| out.status.success())?;
        let login = String::from_utf8_lossy(&login.stdout).to_string() + &String::from_utf8_lossy(&login.stderr);
        let account = if login.contains("ChatGPT") { "ChatGPT" } else { "API key" };
        Some(Self { name: format!("Codex ({account})"), bin, model, gate: super::gate::global() })
    }
}

/// Whether `codex` has its image generation tool turned on.
pub(crate) fn image_generation_on(bin: &Path) -> bool {
    feature_enabled(&features_list(bin), "image_generation")
}

/// Whether `codex features list` (`name  stage  true|false` rows) has
/// `feature` turned on.
fn feature_enabled(list: &str, feature: &str) -> bool {
    list.lines().any(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        words.first() == Some(&feature) && words.last() == Some(&"true")
    })
}

/// `$CODEX_HOME`, else `~/.codex`.
fn codex_home() -> PathBuf {
    crate::agent::models::codex_home().unwrap_or_else(|| PathBuf::from(".codex"))
}

/// The shape to ask for: the image tool draws 3:2, 2:3 or square.
fn shape(aspect: f32) -> &'static str {
    match super::Orientation::of(aspect) {
        super::Orientation::Landscape => "Landscape 3:2 image.",
        super::Orientation::Portrait => "Portrait 2:3 image.",
        super::Orientation::Square => "Square image.",
    }
}

/// What an art run is sent on stdin: the shape, then the (first) art prompt (after
/// a note on the attached reference images, if any).
pub fn message(request: &ArtRequest) -> String {
    match super::prompt::attachments_note(request) {
        None => format!("{} {}", shape(request.aspect), request.prompt(0)),
        Some(note) => format!("{} {note} {}", shape(request.aspect), request.prompt(0)),
    }
}

/// `--image=<file>` for each reference image, attached to the prompt.
fn image_args(references: &[PathBuf]) -> Vec<String> {
    references.iter().map(|path| format!("--image={}", path.display())).collect()
}

/// The command line, without the prompt (which goes on stdin).
fn args(model: Option<&str>, cwd: &Path, isolation: Vec<String>, known: &[String], instructions: &str) -> Vec<String> {
    let mut args: Vec<String> = [
        "exec",
        // Reference images go right after (`image_args`), before a flag,
        // so `--image`'s list doesn't swallow the prompt's `-`.
        "--json",
        "--skip-git-repo-check",
        "--ephemeral",
        "--sandbox",
        "read-only",
        "-c",
        "approval_policy=\"never\"",
    ]
    .map(String::from)
    .into();
    args.extend(isolation);
    args.extend(["--enable".into(), "image_generation".into()]);
    for feature in ALSO_DISABLED {
        if known.iter().any(|known| known == feature) {
            args.extend(["--disable".into(), feature.into()]);
        }
    }
    args.push("-c".into());
    // A JSON string is a valid TOML basic string.
    args.push(format!("developer_instructions={}", Value::from(instructions)));
    args.push("-C".into());
    args.push(cwd.display().to_string());
    if let Some(model) = model {
        args.extend(["-m".into(), model.into()]);
    }
    args.push("-".into());
    args
}

/// What a run's JSONL said: its thread (whose folder holds the image), its
/// last message, and an error.
#[derive(Debug, Default, PartialEq)]
struct RunEvents {
    thread: Option<String>,
    message: Option<String>,
    error: Option<String>,
}

fn read_events(out: &[u8]) -> RunEvents {
    let mut events = RunEvents::default();
    for line in String::from_utf8_lossy(out).lines() {
        let Ok(event) = serde_json::from_str::<Value>(line) else { continue };
        let text = |value: &Value| value.as_str().map(String::from);
        match event["type"].as_str().unwrap_or_default() {
            "thread.started" => events.thread = text(&event["thread_id"]),
            "item.completed" if event["item"]["type"] == "agent_message" => {
                events.message = text(&event["item"]["text"]);
            }
            "turn.failed" => events.error = text(&event["error"]["message"]),
            "error" => events.error = text(&event["message"]),
            _ => {}
        }
    }
    events
}

/// An event's error, to show: some are an API's JSON answer.
fn reason(error: &str) -> String {
    process::readable(&process::api_message(error.as_bytes()))
}

/// The PNGs in `dir`, oldest first.
fn images_in(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("png")))
        .map(|path| (path.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), path))
        .collect();
    files.sort();
    files.into_iter().map(|(_, path)| path).collect()
}

/// `bytes` cropped to `aspect` around its center (cover fit), scaled up if
/// it is less than [`MIN_HEIGHT`] tall, as a PNG.
pub fn cover_fit(bytes: &[u8], aspect: f32) -> anyhow::Result<Vec<u8>> {
    let image = image::load_from_memory(bytes).context("Codex's image can't be read")?;
    let (w, h) = (image.width(), image.height());
    let (cw, ch) = if w as f32 / h as f32 > aspect {
        (((h as f32 * aspect).round() as u32).clamp(1, w), h)
    } else {
        (w, ((w as f32 / aspect).round() as u32).clamp(1, h))
    };
    let mut image = image.crop_imm((w - cw) / 2, (h - ch) / 2, cw, ch);
    if ch < MIN_HEIGHT {
        let width = (MIN_HEIGHT as f32 * aspect).round() as u32;
        image = image.resize_exact(width, MIN_HEIGHT, image::imageops::FilterType::Lanczos3);
    }
    let mut png = Vec::new();
    image.to_rgb8().write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)?;
    Ok(png)
}

/// One image, with a second run if the first went past [`TIMEOUT`]: a run
/// that hangs upstream once usually takes a minute the next time. A run
/// that is only slow (waiting for the image allowance) is never stopped.
/// Each run waits at `gate` while the agent answers.
async fn generate_one(
    bin: PathBuf,
    model: Option<String>,
    request: ArtRequest,
    gate: Arc<ArtGate>,
) -> anyhow::Result<GeneratedImage> {
    match run_in_turn(&bin, model.as_deref(), &request, &gate).await {
        Err(err) if err.is::<process::TimedOut>() => match run_in_turn(&bin, model.as_deref(), &request, &gate).await {
            Err(err) if err.is::<process::TimedOut>() => Err(anyhow!("Codex: {err} (tried twice)")),
            result => result,
        },
        result => result,
    }
}

/// [`run_once`] when it is its turn: when no agent request is in flight.
async fn run_in_turn(
    bin: &Path,
    model: Option<&str>,
    request: &ArtRequest,
    gate: &Arc<ArtGate>,
) -> anyhow::Result<GeneratedImage> {
    let _going = gate.turn().await;
    run_once(bin, model, request).await
}

/// One run, one image; a [`process::TimedOut`] if it takes too long.
async fn run_once(bin: &Path, model: Option<&str>, request: &ArtRequest) -> anyhow::Result<GeneratedImage> {
    let dir = tempdir()?;
    let known = known_features(bin);
    let isolation = isolation_args(&configured_mcp_servers(), &known);
    let mut all = args(model, &dir.0, isolation, &known, &instructions(request));
    // Generate with Reference's images are files only while this run reads
    // them, and come first, in the order their notes number them.
    let files = PhotoFile::all(&request.images)?;
    let paths = files.iter().map(|file| file.path().to_path_buf());
    let images: Vec<PathBuf> = paths.chain(request.references.iter().cloned()).collect();
    all.splice(1..1, image_args(&images));
    let mut command = crate::find_bin::command(bin);
    command.args(all).current_dir(&dir.0);
    let input = message(request);
    let ran = process::run_for(command, input.into_bytes(), Some(TIMEOUT)).await;
    drop(files);
    let out = match ran {
        Ok(out) => out,
        Err(err) => {
            // A stopped run may have saved an image, or will no more.
            if let Some(timed_out) = err.downcast_ref::<process::TimedOut>() {
                drop(RemoveImages(
                    read_events(&timed_out.out).thread.and_then(|thread| images_folder(&codex_home(), &thread)),
                ));
                return Err(err);
            }
            // Its events say why, if it got that far.
            if let Some(failed) = err.downcast_ref::<process::Failed>() {
                let events = read_events(&failed.out);
                drop(RemoveImages(events.thread.and_then(|thread| images_folder(&codex_home(), &thread))));
                if let Some(error) = events.error {
                    bail!("Codex: {}", reason(&error));
                }
            }
            bail!("Codex: {err:#}");
        }
    };
    let events = read_events(&out);
    // The image is the app's now; Codex keeps no record of an ephemeral run.
    let folder = RemoveImages(events.thread.as_ref().and_then(|thread| images_folder(&codex_home(), thread)));
    if let Some(error) = &events.error {
        bail!("Codex: {}", reason(error));
    }
    let folder = folder.0.as_deref().ok_or_else(|| anyhow!("Codex started no thread"))?;
    let Some(file) = images_in(folder).into_iter().next() else {
        let said = events.message.map(|said| process::readable(&said)).unwrap_or_default();
        let said = if said.trim_end_matches('.').eq_ignore_ascii_case("done") { String::new() } else { said };
        bail!("Codex made no image{}", if said.is_empty() { String::new() } else { format!(": {said}") });
    };
    let bytes = std::fs::read(&file).with_context(|| format!("couldn't read {}", file.display()))?;
    Ok(GeneratedImage { bytes: cover_fit(&bytes, request.aspect)? })
}

/// Where Codex saves a thread's images, under `home`; none for a thread id
/// that isn't a plain folder name.
fn images_folder(home: &Path, thread: &str) -> Option<PathBuf> {
    let plain = !thread.is_empty() && !thread.contains(['/', '\\', '.']);
    plain.then(|| home.join("generated_images").join(thread))
}

/// A run's images folder, removed when dropped, whether the run made an
/// image, failed or was stopped.
struct RemoveImages(Option<PathBuf>);

impl Drop for RemoveImages {
    fn drop(&mut self) {
        if let Some(folder) = &self.0 {
            std::fs::remove_dir_all(folder).ok();
        }
    }
}

/// How the name of a run's folder ends.
const FOLDER_SUFFIX: &str = "-codex";

/// The process whose run made the temporary folder `name` ([`tempdir`]),
/// if it is one.
pub fn folder_of(name: &str) -> Option<i32> {
    let (pid, n) = name.strip_prefix(process::TEMP_PREFIX)?.strip_suffix(FOLDER_SUFFIX)?.split_once('-')?;
    n.parse::<u64>().ok()?;
    pid.parse().ok()
}

/// An empty folder for a run to work in, removed when dropped; what a
/// crash leaves, the next launch deletes ([`super::photo::sweep`]).
struct TempDir(PathBuf);

fn tempdir() -> anyhow::Result<TempDir> {
    let file = process::TempFile::new(FOLDER_SUFFIX);
    let path = file.path().to_path_buf();
    drop(file);
    std::fs::create_dir_all(&path)?;
    Ok(TempDir(path))
}

impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

impl ArtBackend for CodexArtBackend {
    fn name(&self) -> &str {
        &self.name
    }

    fn takes_references(&self) -> bool {
        true
    }

    fn has_image_allowance(&self) -> bool {
        true
    }

    fn max_parallel(&self) -> usize {
        CODEX_MAX_PARALLEL
    }

    /// The ChatGPT account's image allowance: about 5 images every 10
    /// minutes; past it a run waits, without an error, for the window to
    /// open again.
    fn images_per_minute(&self) -> Option<f64> {
        Some(0.5)
    }

    fn generate(&self, request: ArtRequest) -> BoxFuture<'static, anyhow::Result<Generated>> {
        let (bin, model, gate) = (self.bin.clone(), self.model.clone(), self.gate.clone());
        // Runs at once for several images: the "images at once" setting,
        // at most 3.
        let parallel = super::batch::parallel_from_settings().min(CODEX_MAX_PARALLEL);
        // Each run on its own, with its image's prompt: one that fails
        // keeps neither the others' images nor the runs still to come.
        futures::stream::iter(0..request.n.max(1) as usize)
            .map(move |i| generate_one(bin.clone(), model.clone(), request.single(i), gate.clone()))
            .buffered(parallel)
            .collect::<Vec<_>>()
            .map(Generated::gather)
            .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::art::role::{Role, RoleImage};

    #[test]
    fn asks_for_the_shape_of_the_aspect() {
        assert_eq!(shape(1.5), "Landscape 3:2 image.");
        assert_eq!(shape(0.7), "Portrait 2:3 image.");
        assert_eq!(shape(1.0), "Square image.");
        assert_eq!(shape(1.2), "Square image.");
        assert_eq!(shape(0.83), "Square image.");
        assert_eq!(shape(1.21), "Landscape 3:2 image.");
        assert_eq!(shape(0.82), "Portrait 2:3 image.");
    }

    #[test]
    fn reads_the_features_list() {
        let list = "image_detail_original     removed   false\nimage_generation          stable    true\nview_image  stable  false\n";
        assert!(feature_enabled(list, "image_generation"));
        assert!(!feature_enabled(list, "view_image"));
        assert!(!feature_enabled(list, "image"));
        assert!(!feature_enabled("", "image_generation"));
    }

    #[test]
    fn reads_the_thread_and_errors() {
        let out = br#"{"type":"thread.started","thread_id":"01a1-x"}
{"type":"turn.started"}
{"type":"item.completed","item":{"id":"item_0","type":"agent_message","text":"done"}}
{"type":"turn.completed","usage":{}}
"#;
        let events = read_events(out);
        assert_eq!(events.thread.as_deref(), Some("01a1-x"));
        assert_eq!(events.message.as_deref(), Some("done"));
        assert_eq!(events.error, None);
        let failed = read_events(br#"{"type":"turn.failed","error":{"message":"usage limit"}}"#);
        assert_eq!(failed.error.as_deref(), Some("usage limit"));
    }

    #[test]
    fn removes_only_a_threads_own_folder() {
        let home = std::env::temp_dir().join(format!("mtg-codex-home-{}", std::process::id()));
        let folder = home.join("generated_images").join("01a1-x");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("exec-1.png"), b"png").unwrap();
        for thread in ["..", "", "a/b", "../x"] {
            assert_eq!(images_folder(&home, thread), None, "{thread}");
        }
        assert_eq!(images_folder(&home, "01a1-x").as_ref(), Some(&folder));
        drop(RemoveImages(images_folder(&home, "01a1-x")));
        assert!(!folder.exists());
        assert!(home.join("generated_images").exists());
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_runs_folder_says_whose_it_is() {
        let dir = tempdir().unwrap();
        let name = dir.0.file_name().unwrap().to_str().unwrap();
        assert_eq!(folder_of(name), Some(std::process::id() as i32), "{name}");
        assert_eq!(folder_of("mtg-art-12-3.json"), None);
    }

    #[test]
    fn enables_images_and_disables_the_shell() {
        let known = ["shell_tool".to_string(), "plugins".to_string()];
        let args = args(None, Path::new("/tmp/x"), isolation_args(&[], &known), &known, INSTRUCTIONS);
        assert!(args.windows(2).any(|pair| pair == ["--enable", "image_generation"]));
        assert!(args.windows(2).any(|pair| pair == ["--disable", "shell_tool"]));
        assert!(args.windows(2).any(|pair| pair == ["--disable", "plugins"]));
        assert!(!args.iter().any(|arg| arg == "skill_search"), "unknown features aren't passed");
        assert!(args.windows(2).any(|pair| pair == ["--sandbox", "read-only"]));
        assert!(args.windows(2).any(|pair| pair == ["-C", "/tmp/x"]));
        assert_eq!(args.last().map(String::as_str), Some("-"));
        assert_eq!(shape(632. / 468.), "Landscape 3:2 image.");
    }

    #[test]
    fn attaches_reference_images_before_the_flags() {
        let references = vec![PathBuf::from("/set/art styles/references/a.jpg")];
        let mut all = args(None, Path::new("/tmp/x"), Vec::new(), &[], INSTRUCTIONS);
        all.splice(1..1, image_args(&references));
        assert_eq!(all[..3], ["exec", "--image=/set/art styles/references/a.jpg", "--json"]);
        let request = ArtRequest {
            prompts: vec!["A myr.".into()],
            aspect: 1.35,
            n: 1,
            seed: "Myr".into(),
            frame: card::Frame::Artifact,
            references,
            images: Vec::new(),
        };
        assert!(message(&request).starts_with("Landscape 3:2 image. The attached image(s) are style references"));
    }

    /// A fake `codex` that keeps its arguments, its input and what the
    /// photo's file held, then fails (or waits, to be canceled).
    #[cfg(unix)]
    fn photo_run(dir: &Path, then: &str) -> (PathBuf, ArtRequest) {
        let body = format!(
            "[ \"$1\" = exec ] || exit 0\nprintf '%s\\n' \"$@\" > '{0}/args'\ncat > '{0}/input'\n\
             cp \"${{2#--image=}}\" '{0}/seen'\n{then}",
            dir.display()
        );
        let photo = super::super::photo::Photo::decode(&super::super::photo::tests::png(3, 24, 24)).unwrap();
        let request = ArtRequest {
            prompts: vec!["A knight.".into()],
            aspect: 1.35,
            n: 1,
            seed: "Knight".into(),
            frame: card::Frame::White,
            references: vec![PathBuf::from("/set/style.jpg")],
            images: vec![RoleImage::new(Arc::new(photo), Role::Character, "")],
        };
        (crate::cli_process::tests::fake_cli(dir, "codex", &body), request)
    }

    /// The photo's file in the arguments the fake `codex` kept.
    #[cfg(unix)]
    fn photo_arg(dir: &Path) -> PathBuf {
        let args = std::fs::read_to_string(dir.join("args")).unwrap();
        let lines: Vec<&str> = args.lines().collect();
        assert_eq!((lines[0], lines[2]), ("exec", "--image=/set/style.jpg"), "the photo first, then the style's");
        PathBuf::from(lines[1].strip_prefix("--image=").unwrap())
    }

    #[test]
    #[cfg(unix)]
    fn a_photo_is_a_file_only_while_codex_runs() {
        let _children = crate::cli_process::tests::GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let failed = r#"echo '{"type":"turn.failed","error":{"message":"usage limit"}}'"#;
        let (bin, request) = photo_run(dir.path(), failed);
        let err = futures::executor::block_on(run_once(&bin, None, &request)).unwrap_err();
        assert!(err.to_string().contains("usage limit"), "{err}");
        assert_eq!(std::fs::read(dir.path().join("seen")).unwrap(), request.images[0].image.jpeg());
        let file = photo_arg(dir.path());
        assert!(!file.exists() && !file.parent().unwrap().exists(), "deleted after the run");
        let input = std::fs::read_to_string(dir.path().join("input")).unwrap();
        assert!(input.contains(super::super::prompt::PHOTO_NOTE) && input.ends_with("A knight."), "{input}");
        assert!(input.contains(super::super::prompt::PERSON_SAFETY), "always, whatever the card says: {input}");
        assert!(input.contains(super::super::prompt::REFERENCES_AFTER_IMAGES_NOTE));
        let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
        assert!(args.contains("answer with only: done. Give the tool the attached images"), "{args}");
    }

    /// Codex's own words reach the person: its answer when the image tool
    /// refused, and its error event, also when it exits with an error.
    #[test]
    #[cfg(unix)]
    fn a_refusal_shows_its_reason() {
        let _children = crate::cli_process::tests::GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let thread = r#"echo '{"type":"thread.started","thread_id":"mtg-test-no-such-thread"}'"#;
        let answer = |text: &str| {
            format!(r#"{thread}; echo '{{"type":"item.completed","item":{{"type":"agent_message","text":"{text}"}}}}'"#)
        };
        let failed = r#"{"type":"turn.failed","error":{"message":"{\"error\":{\"message\":\"Rejected by the safety system.\"}}"}}"#;
        for (then, said) in [
            (
                answer("The image was refused: it breaks the content policy."),
                "Codex made no image: The image was refused: it breaks the content policy.",
            ),
            (answer("done"), "Codex made no image"),
            (format!("{thread}; echo '{failed}'"), "Codex: Rejected by the safety system."),
            (format!("{thread}; echo '{failed}'; exit 1"), "Codex: Rejected by the safety system."),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let (bin, request) = photo_run(dir.path(), &then);
            let err = futures::executor::block_on(run_once(&bin, None, &request)).unwrap_err();
            assert_eq!(err.to_string(), said);
        }
    }

    #[test]
    #[cfg(unix)]
    fn canceling_deletes_the_photos_file() {
        let _children = crate::cli_process::tests::GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let (bin, request) = photo_run(dir.path(), "echo > \"$(dirname \"$0\")/waiting\"; exec sleep 20");
        let held = Arc::downgrade(&request.images[0].image);
        let gate = Arc::new(ArtGate::default());
        let mut answer = Box::pin(generate_one(bin, None, request, gate));
        assert!(futures::FutureExt::now_or_never(&mut answer).is_none(), "still running");
        crate::cli_process::tests::wait_for(&dir.path().join("waiting"));
        let file = photo_arg(dir.path());
        assert!(file.exists());
        drop(answer);
        assert!(!file.exists() && !file.parent().unwrap().exists());
        assert!(held.upgrade().is_none(), "out of memory too");
    }

    #[test]
    fn crops_to_the_art_window() {
        let mut png = Vec::new();
        image::RgbImage::new(1536, 1024).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let fitted = image::load_from_memory(&cover_fit(&png, 632. / 468.).unwrap()).unwrap();
        assert_eq!((fitted.width(), fitted.height()), (1383, 1024));
        let mut small = Vec::new();
        image::RgbImage::new(600, 400).write_to(&mut Cursor::new(&mut small), image::ImageFormat::Png).unwrap();
        let fitted = image::load_from_memory(&cover_fit(&small, 632. / 468.).unwrap()).unwrap();
        assert_eq!((fitted.width(), fitted.height()), (1264, MIN_HEIGHT));
    }
}
