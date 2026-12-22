//! The OpenAI Images API: `POST /v1/images/generations` with `gpt-image-1`
//! (the OpenAI model setting, `MTG_OPENAI_IMAGE_MODEL`, picks another, such as `gpt-image-1-mini`), at
//! the size nearest the art window (1536 × 1024 for M15 cards), quality
//! setting (`MTG_ART_QUALITY`) (`low`, `medium`, the default, or `high`). Needs
//! `OPENAI_API_KEY` ([`super::keys`]). The images come back as base64 PNGs.
//! A style with reference images goes to `POST /v1/images/edits` instead,
//! the images attached as `image[]` with a note that they show the style.
//! Images with different prompts (each framed its own way) go in calls of
//! their own, at the same time ([`ArtRequest::by_prompt`]).

use anyhow::{Context as _, anyhow, bail};
use base64::Engine as _;
use futures::FutureExt as _;
use futures::future::BoxFuture;
use serde_json::{Value, json};

use super::{ArtBackend, ArtRequest, Generated, GeneratedImage, keys, process};

const URL: &str = "https://api.openai.com/v1/images/generations";
const EDITS_URL: &str = "https://api.openai.com/v1/images/edits";

pub struct OpenAiBackend {
    model: String,
    quality: String,
    name: String,
}

impl OpenAiBackend {
    /// The backend, if there is an API key.
    pub fn detect() -> Option<Self> {
        keys::get("OPENAI_API_KEY")?;
        let model = crate::settings::get(crate::settings::Key::OpenAiImageModel);
        let quality = crate::settings::get(crate::settings::Key::ArtQuality);
        Some(Self { name: format!("OpenAI {model}"), model, quality })
    }
}

/// The supported size nearest `aspect`.
fn size(aspect: f32) -> &'static str {
    match super::Orientation::of(aspect) {
        super::Orientation::Landscape => "1536x1024",
        super::Orientation::Portrait => "1024x1536",
        super::Orientation::Square => "1024x1024",
    }
}

fn body(model: &str, quality: &str, request: &ArtRequest) -> Value {
    json!({
        "model": model,
        "prompt": request.prompt(0),
        "n": request.n,
        "size": size(request.aspect),
        "quality": quality,
        "output_format": "png",
    })
}

/// The form fields of an edits request (with reference images).
fn form(model: &str, quality: &str, request: &ArtRequest) -> Vec<(&'static str, String)> {
    vec![
        ("model", model.to_string()),
        ("prompt", format!("{} {}", super::prompt::REFERENCES_NOTE, request.prompt(0))),
        ("n", request.n.to_string()),
        ("size", size(request.aspect).to_string()),
        ("quality", quality.to_string()),
        ("output_format", "png".to_string()),
    ]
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

    fn seconds_per_image(&self) -> u32 {
        20
    }

    fn takes_references(&self) -> bool {
        true
    }

    fn generate(&self, request: ArtRequest) -> BoxFuture<'static, anyhow::Result<Generated>> {
        let calls = request.by_prompt().into_iter().map(|part| {
            let body = body(&self.model, &self.quality, &part);
            let form = form(&self.model, &self.quality, &part);
            async move {
                let key = keys::get("OPENAI_API_KEY").ok_or_else(|| anyhow!("OPENAI_API_KEY isn't set"))?;
                let headers = [format!("Authorization: Bearer {key}")];
                let response = if part.references.is_empty() {
                    process::post_json(URL, &headers, &body).await
                } else {
                    let files: Vec<(&str, &std::path::Path)> =
                        part.references.iter().map(|path| ("image[]", path.as_path())).collect();
                    process::post_form(EDITS_URL, &headers, &form, &files).await
                }
                .map_err(|err| anyhow!("OpenAI: {err:#}"))?;
                images(&response)
            }
        });
        futures::future::join_all(calls).map(Generated::gather_calls).boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> ArtRequest {
        ArtRequest {
            prompts: vec!["A red dragon".into()],
            aspect: 632. / 468.,
            n: 2,
            seed: "Dragon".into(),
            frame: card::Frame::Red,
            references: Vec::new(),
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
        // The thresholds themselves are square.
        assert_eq!(size(1.2), "1024x1024");
        assert_eq!(size(0.83), "1024x1024");
        assert_eq!(size(1.21), "1536x1024");
        assert_eq!(size(0.82), "1024x1536");
    }

    #[test]
    fn references_add_the_style_note() {
        let fields = form("gpt-image-1", "low", &request());
        let prompt = &fields.iter().find(|(name, _)| *name == "prompt").unwrap().1;
        assert!(prompt.starts_with(crate::art::prompt::REFERENCES_NOTE) && prompt.ends_with("A red dragon"));
        assert!(fields.contains(&("size", "1536x1024".into())));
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
