//! fal.ai's Flux: `POST https://fal.run/<model>` (the fal.ai model setting,
//! `MTG_FAL_MODEL`; default
//! `fal-ai/flux/dev`; `fal-ai/flux/schnell` is cheaper and faster) with the
//! art window's shape as a custom `image_size`, then the images fetched
//! from the URLs in the answer. Needs `FAL_KEY` ([`super::keys`]). Images
//! with different prompts (each framed its own way) go in calls of their
//! own, at the same time ([`ArtRequest::by_prompt`]).

use anyhow::{Context as _, anyhow, bail};
use futures::FutureExt as _;
use futures::future::BoxFuture;
use serde_json::{Value, json};

use super::{ArtBackend, ArtRequest, Generated, GeneratedImage, keys, process, size_for};

pub struct FalBackend {
    model: String,
    name: String,
}

impl FalBackend {
    /// The backend, if there is a key.
    pub fn detect() -> Option<Self> {
        Self::detect_with_model(crate::settings::get(crate::settings::Key::FalModel))
    }

    pub(super) fn detect_with_model(model: String) -> Option<Self> {
        keys::get("FAL_KEY")?;
        let model = model.trim_matches('/').to_string();
        Some(Self { name: format!("fal.ai {}", model.trim_start_matches("fal-ai/")), model })
    }
}

fn body(request: &ArtRequest) -> Value {
    let (width, height) = size_for(request.aspect, 1216);
    json!({
        "prompt": request.prompt(0),
        "image_size": {"width": width, "height": height},
        "num_images": request.n,
        "output_format": "png",
        "enable_safety_checker": true,
    })
}

/// The image URLs in an answer.
fn urls(response: &[u8]) -> anyhow::Result<Vec<String>> {
    let value: Value = serde_json::from_slice(response).context("fal.ai's answer isn't JSON")?;
    if let Some(detail) = value.get("detail") {
        bail!("fal.ai: {}", detail.as_str().map(String::from).unwrap_or_else(|| detail.to_string()));
    }
    let images = value["images"].as_array().ok_or_else(|| anyhow!("fal.ai sent no images"))?;
    images
        .iter()
        .map(|image| image["url"].as_str().map(String::from).ok_or_else(|| anyhow!("an image without a URL")))
        .collect()
}

impl ArtBackend for FalBackend {
    fn name(&self) -> &str {
        &self.name
    }

    fn seconds_per_image(&self) -> u32 {
        10
    }

    fn generate(&self, request: ArtRequest) -> BoxFuture<'static, anyhow::Result<Generated>> {
        let calls = request.by_prompt().into_iter().map(|part| {
            let url = format!("https://fal.run/{}", self.model);
            let body = body(&part);
            async move {
                let key = keys::get("FAL_KEY").ok_or_else(|| anyhow!("FAL_KEY isn't set"))?;
                let headers = [format!("Authorization: Key {key}")];
                let response =
                    process::post_json(&url, &headers, &body).await.map_err(|err| anyhow!("fal.ai: {err:#}"))?;
                // Each image's download at once, in order.
                let images = urls(&response)?.into_iter().map(|url| async move {
                    let bytes = if let Some(data) = url.strip_prefix("data:") {
                        use base64::Engine as _;
                        let b64 = data.split_once(',').map(|(_, b64)| b64).unwrap_or_default();
                        base64::engine::general_purpose::STANDARD.decode(b64)?
                    } else {
                        process::get(&url).await?
                    };
                    anyhow::Ok(GeneratedImage { bytes })
                });
                futures::future::try_join_all(images).await
            }
        });
        futures::future::join_all(calls).map(Generated::gather_calls).boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_for_the_art_windows_shape() {
        let request = ArtRequest {
            prompts: vec!["A forest".into()],
            aspect: 632. / 468.,
            n: 4,
            seed: "Forest".into(),
            frame: card::Frame::Green,
            references: Vec::new(),
            images: Vec::new(),
        };
        let body = body(&request);
        assert_eq!(body["image_size"], json!({"width": 1216, "height": 896}));
        assert_eq!(body["num_images"], 4);
    }

    #[test]
    fn reads_urls_and_errors() {
        let ok = br#"{"images": [{"url": "https://fal.media/a.png", "width": 1216}], "seed": 1}"#;
        assert_eq!(urls(ok).unwrap(), ["https://fal.media/a.png"]);
        assert!(urls(br#"{"detail": "Unauthorized"}"#).unwrap_err().to_string().contains("Unauthorized"));
    }
}
