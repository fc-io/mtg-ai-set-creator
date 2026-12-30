//! The OpenAI Images API: `POST /v1/images/generations` with
//! `gpt-image-2.6-sunburst` (the OpenAI model setting,
//! `MTG_OPENAI_IMAGE_MODEL`, picks another, such as the faster
//! `gpt-image-2.6-flare`), at the size nearest the art window (1536 × 1024
//! for M15 cards) and the OpenAI quality setting (`MTG_ART_QUALITY`: `low`,
//! `medium`, the default, `high`, `xhigh` or `max`). Needs
//! `OPENAI_API_KEY` ([`super::keys`]). The images come back as base64 PNGs.
//! A style with reference images goes to `POST /v1/images/edits` instead,
//! the images attached as `image[]` with a note that they show the style;
//! so does Generate with Reference's image, first and with its role's note.
//! Those requests are forms, not JSON, on purpose: OpenAI may keep a first
//! edit sent to Sunburst as JSON for 30 days ("stored edits", on by
//! default), and a person's photo shouldn't be.
//! Images with different prompts (each framed its own way) go in calls of
//! their own, at the same time ([`ArtRequest::by_prompt`]).

use anyhow::{Context as _, anyhow, bail};
use base64::Engine as _;
use futures::FutureExt as _;
use futures::future::BoxFuture;
use serde_json::{Value, json};

use super::photo::PhotoFile;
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
        Self::detect_with_model(crate::settings::get(crate::settings::Key::OpenAiImageModel))
    }

    pub(super) fn detect_with_model(model: String) -> Option<Self> {
        keys::get("OPENAI_API_KEY")?;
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

/// The form fields of an edits request (with images).
fn form(model: &str, quality: &str, request: &ArtRequest) -> Vec<(&'static str, String)> {
    let note = super::prompt::attachments_note(request).map(|note| note + " ").unwrap_or_default();
    vec![
        ("model", model.to_string()),
        ("prompt", format!("{note}{}", request.prompt(0))),
        ("n", request.n.to_string()),
        ("size", size(request.aspect).to_string()),
        ("quality", quality.to_string()),
        ("output_format", "png".to_string()),
    ]
}

/// Posts an edits request to `url`: Generate with Reference's images first,
/// files only until `curl` is done with them, then the style's images.
async fn edit(url: &str, headers: &[String], form: &[(&str, String)], request: &ArtRequest) -> anyhow::Result<Vec<u8>> {
    let files = PhotoFile::all(&request.images)?;
    let paths = files.iter().map(PhotoFile::path).chain(request.references.iter().map(std::path::PathBuf::as_path));
    let parts: Vec<(&str, &std::path::Path)> = paths.map(|path| ("image[]", path)).collect();
    process::post_form(url, headers, form, &parts).await
}

/// `err` as it is shown: "OpenAI refused to make this image: <its reason>"
/// for a refusal.
fn told(err: anyhow::Error) -> anyhow::Error {
    if err.is::<process::Refused>() { anyhow!("OpenAI {err}") } else { anyhow!("OpenAI: {err:#}") }
}

/// The images in a response, or its error message.
fn images(response: &[u8]) -> anyhow::Result<Vec<GeneratedImage>> {
    let value: Value = serde_json::from_slice(response).context("OpenAI's answer isn't JSON")?;
    if let Some(message) = value["error"]["message"].as_str() {
        bail!("OpenAI: {}", process::readable(message));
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
                let response = if part.references.is_empty() && part.images.is_empty() {
                    process::post_json(URL, &headers, &body).await
                } else {
                    edit(EDITS_URL, &headers, &form, &part).await
                }
                .map_err(told)?;
                images(&response)
            }
        });
        futures::future::join_all(calls).map(Generated::gather_calls).boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::role::{Role, RoleImage};

    fn request() -> ArtRequest {
        ArtRequest {
            prompts: vec!["A red dragon".into()],
            aspect: 632. / 468.,
            n: 2,
            seed: "Dragon".into(),
            frame: card::Frame::Red,
            references: Vec::new(),
            images: Vec::new(),
        }
    }

    #[test]
    fn asks_for_the_landscape_size() {
        let body = body("gpt-image-2.6-sunburst", "medium", &request());
        assert_eq!(body["size"], "1536x1024");
        assert_eq!(body["n"], 2);
        assert_eq!(body["model"], "gpt-image-2.6-sunburst");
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
        let styled = ArtRequest { references: vec!["/set/style.jpg".into()], ..request() };
        let fields = form("gpt-image-2.6-sunburst", "low", &styled);
        let prompt = &fields.iter().find(|(name, _)| *name == "prompt").unwrap().1;
        assert!(prompt.starts_with(crate::art::prompt::REFERENCES_NOTE) && prompt.ends_with("A red dragon"));
        assert!(fields.contains(&("size", "1536x1024".into())));
    }

    /// A server for one request, answering `status` and `body`: its URL,
    /// and what it got.
    fn serve(status: &'static str, body: &'static str) -> (String, std::thread::JoinHandle<Vec<u8>>) {
        use std::io::{Read as _, Write as _};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1/images/edits", server.local_addr().unwrap());
        let serving = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            stream.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
            let (mut got, mut buffer) = (Vec::new(), [0; 4096]);
            let find = |got: &[u8], text: &[u8]| got.windows(text.len()).position(|window| window == text);
            loop {
                let n = stream.read(&mut buffer).unwrap();
                assert!(n > 0, "the request ended early");
                got.extend(&buffer[..n]);
                let Some(end) = find(&got, b"\r\n\r\n") else { continue };
                let head = String::from_utf8_lossy(&got[..end]).to_lowercase();
                let length = head.lines().find_map(|line| line.strip_prefix("content-length: ")).unwrap();
                if got.len() >= end + 4 + length.trim().parse::<usize>().unwrap() {
                    break;
                }
            }
            let length = body.len();
            write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}").unwrap();
            got
        });
        (url, serving)
    }

    fn with_image(role: Role, take: &str) -> ArtRequest {
        let photo = super::super::photo::Photo::decode(&super::super::photo::tests::png(4, 24, 24)).unwrap();
        ArtRequest { images: vec![RoleImage::new(std::sync::Arc::new(photo), role, take)], ..request() }
    }

    /// A person's photo always goes with the rule on what not to show, and
    /// a refusal comes back with OpenAI's reason.
    #[test]
    fn a_person_goes_with_the_safety_rule_and_a_refusal_with_its_reason() {
        let _children = crate::cli_process::tests::GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let request = with_image(Role::Character, "the smile");
        let (url, serving) = serve(
            "400 Bad Request",
            r#"{"error": {"code": "moderation_blocked", "message": "Your request was rejected by the safety system. If you believe this is an error, contact us at help.openai.com and include the request ID req_1. safety_violations=[sexual]."}}"#,
        );
        let fields = form("gpt-image-2.6-sunburst", "low", &request);
        let err = futures::executor::block_on(edit(&url, &[], &fields, &request)).map_err(told).unwrap_err();
        assert_eq!(
            err.to_string(),
            "OpenAI refused to make this image: Your request was rejected by the safety system. Reason: sexual."
        );
        let got = String::from_utf8_lossy(&serving.join().unwrap()).into_owned();
        assert!(got.contains(crate::art::prompt::PERSON_SAFETY) && got.contains("A red dragon"));
    }

    /// The photo's bytes go in the form `curl` posts, as the first image,
    /// and its file is gone afterwards. The server is this test.
    #[test]
    fn a_photo_goes_in_the_form_and_its_file_goes_after() {
        let _children = crate::cli_process::tests::GUARDED_CHILDREN.read().unwrap_or_else(|e| e.into_inner());
        let request = with_image(Role::Sketch, "the pose");
        let (url, serving) = serve("200 OK", "{}");
        let fields = form("gpt-image-2.6-sunburst", "low", &request);
        assert_eq!(futures::executor::block_on(edit(&url, &[], &fields, &request)).unwrap(), b"{}");
        let got = serving.join().unwrap();
        let has = |bytes: &[u8]| got.windows(bytes.len()).any(|window| window == bytes);
        let jpeg = request.images[0].image.jpeg();
        assert!(has(jpeg) && has(b"name=\"image[]\"; filename=\"photo.jpg\""));
        assert!(has(Role::Sketch.note(1).as_bytes()) && has(b"the user says: \"the pose\"."));
        // Not kept by OpenAI's stored edits, which are JSON's.
        assert!(has(b"multipart/form-data") && !has(b"application/json"));
        // What the 2.6 models take; `input_fidelity` is for older ones.
        let names: Vec<&str> = fields.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, ["model", "prompt", "n", "size", "quality", "output_format"]);
        assert!(!super::super::photo::tests::in_temp(jpeg), "its file is gone");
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
