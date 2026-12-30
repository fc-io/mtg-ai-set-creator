//! The model an art run draws with, as the batch dialogs and the
//! `generate-art` header name it: "Codex (ChatGPT) · gpt-6.2-astra · xhigh
//! · fast (from your Codex config)". Codex's art runs pass only the Codex
//! art model setting (`-m`), so the effort, the service tier and, with the
//! setting empty, the model come from Codex's own config
//! ([`crate::agent::models::codex_config`]). The other backends' names hold
//! their model; OpenAI adds its quality, mflux its steps. Display only:
//! nothing here changes what runs.

use super::ArtBackend;
use crate::agent::models;
use crate::settings::Key;

/// Which backend a name ([`ArtBackend::name`]) is: "Codex (ChatGPT)",
/// "OpenAI gpt-image-2.6-sunburst", "fal.ai flux/dev", "mflux schnell (local)",
/// "Placeholder (no AI)".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Codex,
    OpenAi,
    Fal,
    Mflux,
    Other,
}

impl Kind {
    pub fn of(name: &str) -> Self {
        if name.starts_with("Codex") {
            Kind::Codex
        } else if name.starts_with("OpenAI") {
            Kind::OpenAi
        } else if name.starts_with("fal.ai") {
            Kind::Fal
        } else if name.starts_with("mflux") {
            Kind::Mflux
        } else {
            Kind::Other
        }
    }
}

/// `backend`'s line, from the settings and Codex's config file.
pub fn for_backend(backend: &dyn ArtBackend) -> String {
    let codex = matches!(Kind::of(backend.name()), Kind::Codex).then(models::codex_config).flatten();
    line(backend.name(), crate::settings::get_opt, codex.as_deref())
}

/// Who gets an image sent with a request to `backend`, with the model and
/// whose account: "OpenAI (gpt-image-2.6-sunburst, with your API key)".
pub fn recipient(backend: &dyn ArtBackend) -> String {
    let codex = matches!(Kind::of(backend.name()), Kind::Codex).then(models::codex_config).flatten();
    recipient_of(backend.name(), crate::settings::get_opt, codex.as_deref())
}

/// [`recipient`] of the backend `name`. Codex's model is the one the image
/// is given to, which calls OpenAI's image tool; Codex doesn't say which
/// image model that uses.
fn recipient_of(name: &str, setting: impl Fn(Key) -> Option<String>, codex_config: Option<&str>) -> String {
    match Kind::of(name) {
        Kind::Codex => {
            let model = setting(Key::CodexArtModel)
                .or_else(|| codex_config.and_then(models::config_model))
                .unwrap_or_else(|| "Codex's default model".into());
            let account = if name.contains("ChatGPT") { "via your ChatGPT account" } else { "with your API key" };
            format!("OpenAI ({model}, {account})")
        }
        Kind::OpenAi => format!("OpenAI ({}, with your API key)", name.trim_start_matches("OpenAI").trim()),
        Kind::Fal | Kind::Mflux | Kind::Other => name.to_string(),
    }
}

/// The backend `name`, then what decides its pictures: `setting` reads a
/// setting (`None` when empty), `codex_config` is Codex's config text.
pub fn line(name: &str, setting: impl Fn(Key) -> Option<String>, codex_config: Option<&str>) -> String {
    let more = match Kind::of(name) {
        Kind::Codex => Some(codex(setting(Key::CodexArtModel), codex_config)),
        Kind::OpenAi => setting(Key::ArtQuality).map(|quality| format!("{quality} quality")),
        Kind::Mflux => setting(Key::MfluxSteps).map(|steps| format!("{steps} steps")),
        Kind::Fal | Kind::Other => None,
    };
    match more {
        Some(more) => format!("{name} · {more}"),
        None => name.to_string(),
    }
}

/// "gpt-6.2-astra · xhigh · fast (from your Codex config)", or the art
/// model setting's model first.
fn codex(setting: Option<String>, config: Option<&str>) -> String {
    let mut parts = Vec::new();
    let mut from_config = false;
    match (setting, config.and_then(models::config_model)) {
        (Some(model), _) => parts.push(format!("{model} (art model setting)")),
        (None, Some(model)) => {
            parts.push(model);
            from_config = true;
        }
        (None, None) => parts.push("Codex's default model".to_string()),
    }
    let configured = [config.and_then(models::config_effort), config.and_then(models::config_service_tier)];
    for value in configured.into_iter().flatten() {
        parts.push(value);
        from_config = true;
    }
    let mut text = parts.join(" · ");
    if from_config {
        text.push_str(" (from your Codex config)");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = "model = \"gpt-6.2-astra\"\nmodel_reasoning_effort = \"xhigh\"\nservice_tier = \"fast\"\n";

    fn none(_: Key) -> Option<String> {
        None
    }

    #[test]
    fn codex_names_the_model_effort_and_tier_from_its_config() {
        assert_eq!(
            line("Codex (ChatGPT)", none, Some(CONFIG)),
            "Codex (ChatGPT) · gpt-6.2-astra · xhigh · fast (from your Codex config)"
        );
        let setting = |key| (key == Key::CodexArtModel).then(|| "gpt-image-2".to_string());
        assert_eq!(
            line("Codex (ChatGPT)", setting, Some(CONFIG)),
            "Codex (ChatGPT) · gpt-image-2 (art model setting) · xhigh · fast (from your Codex config)"
        );
        assert_eq!(line("Codex (API key)", setting, None), "Codex (API key) · gpt-image-2 (art model setting)");
        assert_eq!(line("Codex (ChatGPT)", none, None), "Codex (ChatGPT) · Codex's default model");
        assert_eq!(
            line("Codex (ChatGPT)", none, Some("model_reasoning_effort = \"High\"\n")),
            "Codex (ChatGPT) · Codex's default model · high (from your Codex config)"
        );
    }

    #[test]
    fn other_backends_add_their_quality_or_steps() {
        let setting = |key| match key {
            Key::ArtQuality => Some("medium".to_string()),
            Key::MfluxSteps => Some("4".to_string()),
            _ => None,
        };
        assert_eq!(
            line("OpenAI gpt-image-2.6-sunburst", setting, Some(CONFIG)),
            "OpenAI gpt-image-2.6-sunburst · medium quality"
        );
        assert_eq!(line("mflux schnell (local)", setting, None), "mflux schnell (local) · 4 steps");
        assert_eq!(line("fal.ai flux/dev", setting, None), "fal.ai flux/dev");
        assert_eq!(line("Placeholder (no AI)", setting, Some(CONFIG)), "Placeholder (no AI)");
    }

    #[test]
    fn says_who_gets_an_image_with_the_model_and_the_account() {
        let setting = |key| (key == Key::CodexArtModel).then(|| "gpt-6.2-mini".to_string());
        for (name, set, config, said) in [
            ("Codex (ChatGPT)", false, Some(CONFIG), "OpenAI (gpt-6.2-astra, via your ChatGPT account)"),
            ("Codex (ChatGPT)", true, Some(CONFIG), "OpenAI (gpt-6.2-mini, via your ChatGPT account)"),
            ("Codex (ChatGPT)", false, None, "OpenAI (Codex's default model, via your ChatGPT account)"),
            ("Codex (API key)", false, Some(CONFIG), "OpenAI (gpt-6.2-astra, with your API key)"),
            ("OpenAI gpt-image-2.6-sunburst", true, None, "OpenAI (gpt-image-2.6-sunburst, with your API key)"),
        ] {
            let got = if set { recipient_of(name, setting, config) } else { recipient_of(name, none, config) };
            assert_eq!(got, said);
        }
    }

    #[test]
    fn kinds_follow_the_backends_names() {
        assert_eq!(Kind::of("Codex (ChatGPT)"), Kind::Codex);
        assert_eq!(Kind::of("OpenAI gpt-image-2.6-flare"), Kind::OpenAi);
        assert_eq!(Kind::of("fal.ai flux/schnell"), Kind::Fal);
        assert_eq!(Kind::of("mflux dev (local)"), Kind::Mflux);
        assert_eq!(Kind::of(crate::art::placeholder::PlaceholderBackend.name()), Kind::Other);
    }
}
