//! Local Flux on Apple silicon with [mflux](https://github.com/filipstrand/mflux):
//! `mflux-generate --model <MTG_MFLUX_MODEL, default schnell> --steps
//! <MTG_MFLUX_STEPS, default 4> -q 8 --width W --height H --seed S --prompt P
//! --output <file>`, once per image, each with its own prompt (its
//! framing). Free, but the first run downloads the model (many GB) and an
//! image takes from seconds to minutes.
//! `MTG_MFLUX_BIN` points at another executable.

use std::path::PathBuf;

use futures::FutureExt as _;
use futures::future::BoxFuture;

use super::process::{self, TempFile};
use super::{ArtBackend, ArtRequest, Generated, GeneratedImage, size_for};

/// Where `mflux-generate` is often installed (`uv tool install mflux`,
/// `pipx`, Homebrew), for when the app is started with a short `PATH`.
const KNOWN_PLACES: [&str; 3] =
    ["~/.local/bin/mflux-generate", "/opt/homebrew/bin/mflux-generate", "/usr/local/bin/mflux-generate"];

pub struct MfluxBackend {
    bin: PathBuf,
    model: String,
    steps: u32,
    name: String,
}

impl MfluxBackend {
    /// The backend, if `mflux-generate` is installed.
    pub fn detect() -> Option<Self> {
        Self::detect_with_model(crate::settings::get(crate::settings::Key::MfluxModel))
    }

    pub(super) fn detect_with_model(model: String) -> Option<Self> {
        let bin = find()?;
        let steps = crate::settings::get_u32(crate::settings::Key::MfluxSteps);
        Some(Self { name: format!("mflux {model} (local)"), bin, model, steps })
    }
}

pub(crate) fn find() -> Option<PathBuf> {
    crate::find_bin::find(crate::settings::Key::MfluxBin, "mflux-generate", &KNOWN_PLACES)
}

/// The arguments for one image (`request` of one prompt).
fn args(model: &str, steps: u32, request: &ArtRequest, seed: u64, output: &str) -> Vec<String> {
    let (width, height) = size_for(request.aspect, 1024);
    [
        "--model",
        model,
        "--steps",
        &steps.to_string(),
        "-q",
        "8",
        "--width",
        &width.to_string(),
        "--height",
        &height.to_string(),
        "--seed",
        &seed.to_string(),
        "--prompt",
        request.prompt(0),
        "--output",
        output,
    ]
    .map(String::from)
    .into()
}

impl ArtBackend for MfluxBackend {
    fn name(&self) -> &str {
        &self.name
    }

    fn seconds_per_image(&self) -> u32 {
        60
    }

    fn generate(&self, request: ArtRequest) -> BoxFuture<'static, anyhow::Result<Generated>> {
        let (bin, model, steps) = (self.bin.clone(), self.model.clone(), self.steps);
        async move {
            let base = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|time| time.as_secs())
                .unwrap_or_default();
            let mut images = Vec::new();
            for i in 0..request.n {
                let file = TempFile::new(".png");
                let mut command = crate::find_bin::command(&bin);
                command.args(args(
                    &model,
                    steps,
                    &request.single(i as usize),
                    base + i as u64,
                    &file.path().to_string_lossy(),
                ));
                process::run(command, Vec::new()).await?;
                images.push(GeneratedImage { bytes: std::fs::read(file.path())? });
            }
            Ok(images.into())
        }
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_size_seed_and_output() {
        let request = ArtRequest {
            prompts: vec!["An island".into()],
            aspect: 632. / 468.,
            n: 1,
            seed: "Island".into(),
            frame: card::Frame::Blue,
            references: Vec::new(),
            images: Vec::new(),
        };
        let args = args("schnell", 4, &request, 7, "/tmp/x.png");
        let pairs: Vec<_> = args.chunks(2).map(|pair| (pair[0].as_str(), pair[1].as_str())).collect();
        assert!(pairs.contains(&("--width", "1024")));
        assert!(pairs.contains(&("--height", "752")));
        assert!(pairs.contains(&("--seed", "7")));
        assert!(pairs.contains(&("--output", "/tmp/x.png")));
    }
}
