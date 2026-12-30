//! Art generation: an [`ArtBackend`] turns a prompt into images, which the
//! workspace writes as new versions of a card's art (`card art/<card>-<n>.png`,
//! `card::art_versions`). Like an [`AgentBackend`](crate::agent::AgentBackend),
//! a backend never touches the window: `generate` runs in the background,
//! and dropping its future cancels it (the process or request is killed).
//!
//! Backends: the OpenAI Images API ([`openai`], `OPENAI_API_KEY`), fal.ai's
//! Flux ([`fal`], `FAL_KEY`), the signed-in Codex CLI's image generation
//! ([`codex`]), the local `mflux-generate` ([`mflux`]) and placeholder
//! gradients ([`placeholder`]), picked by [`choose_backend`].
//! What they are told is [`prompt::art_prompt`]. Codex's runs wait while
//! the agent answers ([`gate`]). `docs/art.md` has the details.

pub mod batch;
pub mod codex;
pub mod deferred;
pub mod fal;
pub mod framing;
pub mod gate;
pub mod keys;
pub mod mflux;
pub mod model_line;
pub mod openai;
pub mod photo;
pub mod placeholder;
pub(crate) mod process;
pub mod prompt;
pub mod role;
pub(crate) mod symbol_model;
pub mod timing;

use std::sync::Arc;

use card::Frame;
use futures::future::BoxFuture;

/// What to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtRequest {
    /// The whole prompt of each image: the card's scene, its framing
    /// ([`framing`]), the style, no text. One per image, or one for all.
    pub prompts: Vec<String>,
    /// The art window's width over its height (about 1.35 for M15 cards).
    pub aspect: f32,
    /// How many images, 1 to 4.
    pub n: u32,
    /// The card's name and frame, for backends that draw without a model.
    pub seed: String,
    pub frame: Frame,
    /// The style's reference images (`art styles/references/…`), for
    /// backends that take images ([`ArtBackend::takes_references`]).
    pub references: Vec<std::path::PathBuf>,
    /// Generate with Reference's images, each with what it is for, for the
    /// same backends (the app asks for one so far). In memory only
    /// ([`photo`]).
    pub images: Vec<role::RoleImage>,
}

impl ArtRequest {
    /// Image `i`'s prompt (the last one for images past the list).
    pub fn prompt(&self, i: usize) -> &str {
        self.prompts.get(i).or(self.prompts.last()).map_or("", String::as_str)
    }

    /// Image `i` on its own: one prompt, one image.
    pub fn single(&self, i: usize) -> Self {
        Self { prompts: vec![self.prompt(i).to_string()], n: 1, ..self.clone() }
    }

    /// A request for each different prompt, `n` the images that have it:
    /// what a backend that draws several images of one prompt per call
    /// sends (one call when they're all the same).
    pub fn by_prompt(&self) -> Vec<Self> {
        let mut parts: Vec<Self> = Vec::new();
        for i in 0..self.n.max(1) as usize {
            let prompt = self.prompt(i);
            match parts.iter_mut().find(|part| part.prompts[0] == prompt) {
                Some(part) => part.n += 1,
                None => parts.push(Self { n: 1, ..self.single(i) }),
            }
        }
        parts
    }
}

/// One generated image, encoded (PNG, as every backend is asked for).
#[derive(Clone, Debug, PartialEq)]
pub struct GeneratedImage {
    pub bytes: Vec<u8>,
}

/// What a backend drew: the images that came, and why the others didn't
/// (a backend that draws each image on its own, as Codex does, keeps the
/// images of a batch when some of its runs fail).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Generated {
    pub images: Vec<GeneratedImage>,
    pub failed: Vec<String>,
}

impl From<Vec<GeneratedImage>> for Generated {
    fn from(images: Vec<GeneratedImage>) -> Self {
        Self { images, failed: Vec::new() }
    }
}

impl Generated {
    /// The images of runs that each drew one: an error only if none did
    /// (each different message once), else the images and the failures.
    pub fn gather(results: Vec<anyhow::Result<GeneratedImage>>) -> anyhow::Result<Self> {
        let mut generated = Self::default();
        for result in results {
            match result {
                Ok(image) => generated.images.push(image),
                Err(err) => generated.failed.push(format!("{err:#}")),
            }
        }
        if generated.images.is_empty() && !generated.failed.is_empty() {
            let mut messages: Vec<String> = Vec::new();
            for message in generated.failed {
                if !messages.contains(&message) {
                    messages.push(message);
                }
            }
            anyhow::bail!("{}", messages.join("; "));
        }
        Ok(generated)
    }

    /// [`gather`](Self::gather) for calls that each drew several images.
    pub fn gather_calls(results: Vec<anyhow::Result<Vec<GeneratedImage>>>) -> anyhow::Result<Self> {
        let mut each = Vec::new();
        for result in results {
            match result {
                Ok(images) => each.extend(images.into_iter().map(Ok)),
                Err(err) => each.push(Err(err)),
            }
        }
        Self::gather(each)
    }

    /// "1 of 4 images failed: …", if any did.
    pub fn failures(&self) -> Option<String> {
        let first = self.failed.first()?;
        let total = self.images.len() + self.failed.len();
        Some(format!("{} of {total} images failed: {first}", self.failed.len()))
    }
}

pub trait ArtBackend: Send + Sync + 'static {
    /// Shown in the card sidebar ("OpenAI gpt-image-2.6-sunburst").
    fn name(&self) -> &str;

    /// Draws `request.n` images. Runs off the main thread; dropping the
    /// future cancels it.
    fn generate(&self, request: ArtRequest) -> BoxFuture<'static, anyhow::Result<Generated>>;

    /// Whether it shows the model a style's reference images and Generate
    /// with Reference's image; the others draw from the prompt alone.
    fn takes_references(&self) -> bool {
        false
    }

    /// About how long one image takes, for a batch's estimate
    /// ([`timing::estimate`]).
    fn seconds_per_image(&self) -> u32 {
        30
    }

    /// Whether an account allowance spaces its images out: Codex's ChatGPT
    /// sign-in draws about 5 per 10 minutes, then waits, with no error.
    /// A batch's confirmation and the CLI say so.
    fn has_image_allowance(&self) -> bool {
        false
    }

    /// The most images it draws at once: what a batch's "at once" and
    /// several images of one card are held to.
    fn max_parallel(&self) -> usize {
        batch::MAX_PARALLEL
    }

    /// The most images a minute it draws overall, however many run at
    /// once (an account's limit), for a batch's estimate; `None`: none.
    fn images_per_minute(&self) -> Option<f64> {
        None
    }
}

/// Writes an image at `path`, through a temporary file so the watcher never
/// sees half an image, and never through a link a set brought, at `path`
/// or beside it ([`card::project::atomic_write_bytes`]).
pub fn write_image(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    card::project::atomic_write_bytes(path, bytes)
}

/// Writes the image `bytes` as `rel` (relative to `root`), with the
/// extension of their real format ([`card::image_file::named_for`]): a
/// backend that sends a JPEG for `card art/serra_angel-2.png` gets
/// `card art/serra_angel-2.jpg`. Returns the path written.
pub fn write_art(root: &std::path::Path, rel: &str, bytes: &[u8]) -> std::io::Result<String> {
    let rel = card::image_file::named_for(rel, bytes);
    write_image(&root.join(&rel), bytes)?;
    Ok(rel)
}

/// The backend to use: the art backend setting (`openai`, `fal`, `codex`,
/// `mflux` or `placeholder`; `MTG_ART` overrides it, [`crate::settings`])
/// forces one; otherwise (`auto`) the first available of Codex (signed in,
/// with image generation on: a ChatGPT plan, no key), OpenAI (an
/// `OPENAI_API_KEY`), fal.ai (a `FAL_KEY`), `mflux-generate`, and the
/// placeholder. Keys come from
/// the environment or the Keychain ([`keys`]); a forced backend that can't
/// run falls back to the placeholder, with a note on stderr. Unit tests
/// always get the placeholder: they run no one's CLIs.
pub fn choose_backend() -> Arc<dyn ArtBackend> {
    if cfg!(test) {
        return Arc::new(placeholder::PlaceholderBackend);
    }
    let wanted = crate::settings::get(crate::settings::Key::ArtBackend).trim().to_lowercase();
    let openai = || openai::OpenAiBackend::detect().map(|b| Arc::new(b) as Arc<dyn ArtBackend>);
    let fal = || fal::FalBackend::detect().map(|b| Arc::new(b) as Arc<dyn ArtBackend>);
    let codex = || codex::CodexArtBackend::detect().map(|b| Arc::new(b) as Arc<dyn ArtBackend>);
    let mflux = || mflux::MfluxBackend::detect().map(|b| Arc::new(b) as Arc<dyn ArtBackend>);
    let found = match wanted.as_str() {
        "placeholder" => None,
        "openai" => openai(),
        "fal" => fal(),
        "codex" => codex(),
        "mflux" => mflux(),
        other => {
            if !other.is_empty() && other != "auto" {
                eprintln!("art backend {other} isn't openai, fal, codex, mflux or placeholder; picking one");
            }
            codex().or_else(openai).or_else(fal).or_else(mflux)
        }
    };
    if found.is_none() && ["openai", "fal", "codex", "mflux"].contains(&wanted.as_str()) {
        eprintln!("art backend {wanted}, but it has no key or executable; using placeholder art");
    }
    found.unwrap_or_else(|| Arc::new(placeholder::PlaceholderBackend))
}

/// What `generate-art` says, and exits 1 with, when `backend` is the
/// placeholder only because nothing that draws is set up (the setting is
/// `auto` or names a backend that can't run). Asking for `placeholder` is
/// fine.
pub fn missing_image_generation(backend: &dyn ArtBackend) -> Option<&'static str> {
    let wanted = crate::settings::get(crate::settings::Key::ArtBackend).trim().to_lowercase();
    (backend.name() == placeholder::NAME && wanted != "placeholder")
        .then_some("needs image generation: set it up in Settings ▸ AI (or MTG_ART=placeholder for placeholders)")
}

/// Which of the shapes image models draw (3:2, 2:3 or square) suits an
/// art window of `aspect` (width / height).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Landscape,
    Portrait,
    Square,
}

impl Orientation {
    pub fn of(aspect: f32) -> Self {
        if aspect > 1.2 {
            Self::Landscape
        } else if aspect < 0.83 {
            Self::Portrait
        } else {
            Self::Square
        }
    }
}

/// A width and height near `aspect`, `long` pixels on the long side, both
/// multiples of 16 (what diffusion models want).
pub fn size_for(aspect: f32, long: u32) -> (u32, u32) {
    let round16 = |value: f32| ((value / 16.).round() as u32).max(1) * 16;
    if aspect >= 1. {
        (round16(long as f32), round16(long as f32 / aspect))
    } else {
        (round16(long as f32 * aspect), round16(long as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_follow_the_aspect_in_steps_of_16() {
        assert_eq!(size_for(632. / 468., 1024), (1024, 752));
        assert_eq!(size_for(632. / 400., 1216), (1216, 768));
        assert_eq!(size_for(0.75, 1024), (768, 1024));
        assert_eq!(size_for(1., 512), (512, 512));
    }

    #[test]
    fn splits_a_request_by_prompt() {
        let request = ArtRequest {
            prompts: vec!["a".into(), "b".into(), "a".into()],
            aspect: 1.35,
            n: 4,
            seed: "X".into(),
            frame: Frame::Red,
            references: Vec::new(),
            images: Vec::new(),
        };
        assert_eq!(request.prompt(3), "a");
        let parts = request.by_prompt();
        assert_eq!(
            parts.iter().map(|p| (p.prompts.clone(), p.n)).collect::<Vec<_>>(),
            [(vec!["a".to_string()], 3), (vec!["b".to_string()], 1)]
        );
        assert_eq!(request.single(1).prompts, ["b"]);
    }

    #[test]
    fn keeps_the_images_of_a_partly_failed_batch() {
        let image = || Ok(GeneratedImage { bytes: vec![1] });
        let late = || Err(anyhow::anyhow!("Codex: codex took longer than 20 min and was stopped"));
        let generated = Generated::gather(vec![image(), late(), image(), image()]).unwrap();
        assert_eq!(generated.images.len(), 3);
        assert_eq!(
            generated.failures().as_deref(),
            Some("1 of 4 images failed: Codex: codex took longer than 20 min and was stopped")
        );
        assert_eq!(Generated::gather(vec![image()]).unwrap().failures(), None);
        let err = Generated::gather(vec![late(), late()]).unwrap_err();
        assert_eq!(err.to_string(), "Codex: codex took longer than 20 min and was stopped");
        let mixed = Generated::gather(vec![late(), Err(anyhow::anyhow!("Codex: usage limit"))]).unwrap_err();
        assert_eq!(mixed.to_string(), "Codex: codex took longer than 20 min and was stopped; Codex: usage limit");
    }
}
