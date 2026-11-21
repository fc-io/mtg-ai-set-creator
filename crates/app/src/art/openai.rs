//! The OpenAI Images API: `POST /v1/images/generations` with `gpt-image-1`
//! (`MTG_OPENAI_IMAGE_MODEL` picks another, such as `gpt-image-1-mini`), at
//! the size nearest the art window (1536 × 1024 for M15 cards), quality
//! `MTG_ART_QUALITY` (`low`, `medium`, the default, or `high`). Needs
//! `OPENAI_API_KEY` ([`super::keys`]). The images come back as base64 PNGs.

use anyhow::{Context as _, anyhow, bail};
use base64::Engine as _;
use futures::FutureExt as _;
use futures::future::BoxFuture;
use serde_json::{Value, json};

use super::{ArtBackend, ArtRequest, GeneratedImage, keys, process};

const URL: &str = "https://api.openai.com/v1/images/generations";
const DEFAULT_MODEL: &str = "gpt-image-1";

pub struct OpenAiBackend {
    model: String,
    quality: String,
    name: String,
}

impl OpenAiBackend {
    /// The backend, if there is an API key.
    pub fn detect() -> Option<Self> {
        keys::get("OPENAI_API_KEY")?;
        let model = env_or("MTG_OPENAI_IMAGE_MODEL", DEFAULT_MODEL);
        let quality = env_or("MTG_ART_QUALITY", "medium");
        Some(Self {
            name: format!("OpenAI {model}"),
            model,
            quality,
        })
    }
}

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default.to_string())
}

/// The supported size nearest `aspect`.
fn size(aspect: f32) -> &'static str {
    if aspect > 1.2 {
        "1536x1024"
    } else if aspect < 0.83 {
        "1024x1536"
    } else {
        "1024x1024"
    }
}

fn body(model: &str, quality: &str, request: &ArtRequest) -> Value {
    json!({
        "model": model,
        "prompt": request.prompt,
        "n": request.n,
        "size": size(request.aspect),
        "quality": quality,
        "output_format": "png",
    })
}

/// The images in a response, or its error message.
fn images(response: &[u8]) -> anyhow::Result<Vec<GeneratedImage>> {
    let value: Value = serde_json::from_slice(response).context("OpenAI's answer isn't JSON")?;
    if let Some(message) = value["error"]["message"].as_str() {
        bail!("OpenAI: {message}");
    }
    let data = value["data"].as_array().ok_or_else(|| anyhow!("OpenAI sent no images"))?;
    data.iter()
        .map(|item| {
            let b64 = item["b64_json"].as_str().ok_or_else(|| anyhow!("an image without data"))?;
            let bytes = base64::engine::general_purpose::STANDARD.decode(b64)?;
            Ok(GeneratedImage { bytes })
        })
        .collect()
}

impl ArtBackend for OpenAiBackend {
    fn name(&self) -> &str {
        &self.name
    }

    fn generate(&self, request: ArtRequest) -> BoxFuture<'static, anyhow::Result<Vec<GeneratedImage>>> {
        let body = body(&self.model, &self.quality, &request);
        async move {
            let key = keys::get("OPENAI_API_KEY").ok_or_else(|| anyhow!("OPENAI_API_KEY isn't set"))?;
            let headers = [format!("Authorization: Bearer {key}")];
            let response = process::post_json(URL, &headers, &body)
                .await
                .map_err(|err| anyhow!("OpenAI: {err:#}"))?;
            images(&response)
        }
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> ArtRequest {
        ArtRequest {
            prompt: "A red dragon".into(),
            aspect: 632. / 468.,
            n: 2,
            seed: "Dragon".into(),
            frame: card::Frame::Red,
        }
    }

    #[test]
    fn asks_for_the_landscape_size() {
        let body = body("gpt-image-1", "medium", &request());
        assert_eq!(body["size"], "1536x1024");
        assert_eq!(body["n"], 2);
        assert_eq!(body["model"], "gpt-image-1");
        assert_eq!(size(0.7), "1024x1536");
        assert_eq!(size(1.0), "1024x1024");
    }

    #[test]
    fn reads_images_and_errors() {
        let png = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG");
        let ok = format!(r#"{{"data": [{{"b64_json": "{png}"}}]}}"#);
        assert_eq!(images(ok.as_bytes()).unwrap()[0].bytes, b"\x89PNG");
        let err = images(br#"{"error": {"message": "Billing hard limit"}}"#).unwrap_err();
        assert!(err.to_string().contains("Billing hard limit"));
    }
}
