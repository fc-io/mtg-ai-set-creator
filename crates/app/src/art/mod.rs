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
//! What they are told is [`prompt::art_prompt`]. `docs/art.md` has the details.

pub mod batch;
pub mod codex;
pub mod fal;
pub mod keys;
pub mod mflux;
pub mod openai;
pub mod placeholder;
mod process;
pub mod prompt;

use std::sync::Arc;

use card::Frame;
use futures::future::BoxFuture;

/// What to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtRequest {
    /// The whole prompt: the card's scene, the style, no text.
    pub prompt: String,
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
}

/// One generated image, encoded (PNG, as every backend is asked for).
#[derive(Clone, Debug, PartialEq)]
pub struct GeneratedImage {
    pub bytes: Vec<u8>,
}

pub trait ArtBackend: Send + Sync + 'static {
    /// Shown in the card sidebar ("OpenAI gpt-image-1").
    fn name(&self) -> &str;

    /// Draws `request.n` images. Runs off the main thread; dropping the
    /// future cancels it.
    fn generate(&self, request: ArtRequest) -> BoxFuture<'static, anyhow::Result<Vec<GeneratedImage>>>;

    /// Whether it shows the model a style's reference images; the others
    /// draw from the prompt alone.
    fn takes_references(&self) -> bool {
        false
    }

    /// About how long one image takes, for a batch's estimate.
    fn seconds_per_image(&self) -> u32 {
        30
    }
}

/// Writes an image at `path`, through a temporary file so the watcher never
/// sees half an image.
pub fn write_image(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let partial = path.with_extension("png.partial");
    std::fs::write(&partial, bytes)?;
    std::fs::rename(&partial, path)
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
/// forces one; otherwise (`auto`) the first available of OpenAI (an
/// `OPENAI_API_KEY`), fal.ai (a `FAL_KEY`), Codex (signed in, with image
/// generation on), `mflux-generate`, and the placeholder. Keys come from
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
            openai().or_else(fal).or_else(codex).or_else(mflux)
        }
    };
    if found.is_none() && ["openai", "fal", "codex", "mflux"].contains(&wanted.as_str()) {
        eprintln!("art backend {wanted}, but it has no key or executable; using placeholder art");
    }
    found.unwrap_or_else(|| Arc::new(placeholder::PlaceholderBackend))
}

/// The art path a card's generated versions are numbered after
/// (`card art/<base>.png` → `card art/<base>-<n>.png`), always in `card art/`, named so
/// they match the card ([`card::art_versions::version_base`]).
pub fn version_base(root: &std::path::Path, card: &card::Card) -> String {
    card::art_versions::version_base(root, card)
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
}
