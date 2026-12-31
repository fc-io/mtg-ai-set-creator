//! A set symbol can use a different model from ordinary art. The choice
//! belongs to the person, never to a downloaded or shared set.
use super::{ArtBackend, codex, fal, mflux, openai};
use crate::agent::models::{self, Engine};
use crate::settings::{self, Key};
use anyhow::{Context, Result, ensure};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Provider {
    Codex,
    OpenAi,
    Fal,
    Mflux,
}

impl Provider {
    pub const ALL: [Provider; 4] = [Self::Codex, Self::OpenAi, Self::Fal, Self::Mflux];

    pub fn id(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::OpenAi => "openai",
            Self::Fal => "fal",
            Self::Mflux => "mflux",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::OpenAi => "OpenAI Images",
            Self::Fal => "fal.ai",
            Self::Mflux => "mflux (local)",
        }
    }
    pub fn key(self) -> Key {
        match self {
            Self::Codex => Key::CodexArtModel,
            Self::OpenAi => Key::OpenAiImageModel,
            Self::Fal => Key::FalModel,
            Self::Mflux => Key::MfluxModel,
        }
    }

    /// Reading credentials or asking the CLI must not block drawing.
    pub fn connected() -> Vec<Self> {
        if cfg!(test) {
            return Vec::new();
        }
        let mut providers = Vec::new();
        if codex::CodexArtBackend::detect().is_some() {
            providers.push(Self::Codex);
        }
        if openai::OpenAiBackend::detect().is_some() {
            providers.push(Self::OpenAi);
        }
        if fal::FalBackend::detect().is_some() {
            providers.push(Self::Fal);
        }
        if mflux::MfluxBackend::detect().is_some() {
            providers.push(Self::Mflux);
        }
        providers
    }

    /// Include configured and custom IDs even when they aren't in presets.
    pub fn models(self, current: Option<&Choice>) -> Vec<String> {
        let mut ids = Vec::new();
        let mut push = |s: &str| {
            if !s.is_empty() && !ids.iter().any(|id| id == s) {
                ids.push(s.to_string());
            }
        };
        push(&settings::get(self.key()));
        if let Some(choice) = current.filter(|c| c.provider == self) {
            push(&choice.model);
        }
        match self {
            Self::Codex => {
                let available = models::cached().unwrap_or_default();
                if let Some(id) = available.codex_default.as_deref() {
                    push(id);
                }
                let list = available.models(Engine::Codex);
                if list.is_empty() {
                    for id in models::CODEX_FALLBACK {
                        push(id);
                    }
                } else {
                    for m in list {
                        push(&m.id);
                    }
                }
            }
            Self::OpenAi => {
                for id in settings::IMAGE_MODELS {
                    push(id);
                }
            }
            Self::Fal => {
                push("fal-ai/flux/dev");
                push("fal-ai/flux/schnell");
            }
            Self::Mflux => {
                push("schnell");
                push("dev");
            }
        }
        ids
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Choice {
    pub provider: Provider,
    pub model: String,
}

impl Choice {
    pub fn new(provider: Provider, model: &str) -> Result<Self> {
        let model = model.trim();
        ensure!(
            !model.is_empty()
                && model.len() <= 200
                && model.starts_with(|c: char| c.is_ascii_alphanumeric())
                && !model.contains("..")
                && !model.ends_with('/')
                && !model.contains("//")
                && model.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.:/@+".contains(&c)),
            "Enter a valid {} model ID.",
            provider.label()
        );
        Ok(Self { provider, model: model.to_owned() })
    }
    pub fn parse(value: &str) -> Result<Option<Self>> {
        if value.trim().is_empty() {
            return Ok(None);
        }
        let (prefix, model) = value.split_once(':').context("Choose a set symbol model or use the art default.")?;
        let provider = match prefix {
            "codex" => Provider::Codex,
            "openai" => Provider::OpenAi,
            "fal" => Provider::Fal,
            "mflux" => Provider::Mflux,
            _ => anyhow::bail!("Unknown set symbol provider. Choose another model."),
        };
        Ok(Some(Self::new(provider, model)?))
    }
    pub fn current() -> Result<Option<Self>> {
        Self::parse(&settings::get(Key::SymbolModel))
    }
    pub fn value(&self) -> String {
        format!("{}:{}", self.provider.id(), self.model)
    }
    pub fn label(&self) -> String {
        format!("{} · {}", self.provider.label(), self.model)
    }

    /// Never change the workspace's art backend, even temporarily. If the
    /// requested provider is no longer available, don't try another account.
    pub fn backend(&self) -> Result<Arc<dyn ArtBackend>> {
        ensure!(!cfg!(test), "Tests use a simulated art backend");
        let model = self.model.clone();
        let backend: Option<Arc<dyn ArtBackend>> = match self.provider {
            Provider::Codex => codex::CodexArtBackend::detect_with_model(Some(model)).map(|b| Arc::new(b) as _),
            Provider::OpenAi => openai::OpenAiBackend::detect_with_model(model).map(|b| Arc::new(b) as _),
            Provider::Fal => fal::FalBackend::detect_with_model(model).map(|b| Arc::new(b) as _),
            Provider::Mflux => mflux::MfluxBackend::detect_with_model(model).map(|b| Arc::new(b) as _),
        };
        backend.with_context(|| {
            format!(
                "{} is unavailable. Choose a different model or reconnect it in Settings → AI.",
                self.provider.label()
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Settings, resolve_in};

    #[test]
    fn model_picks_round_trip_and_leave_chat_and_art_alone() {
        let before = "[agent]\nbackend='codex'\ncodex_model='chat'\n[art]\nbackend='openai'\nopenai_model='regular'\n";
        assert!(!Key::SymbolModel.affects_agent() && !Key::SymbolModel.affects_art());
        for id in ["codex:my-model", "openai:my-image-model", "mflux:dev", "fal:fal-ai/flux/schnell"] {
            let choice = Choice::parse(id).unwrap().unwrap();
            assert_eq!(choice.value(), id);
            let text = Settings::edit(before, Key::SymbolModel, Some(&choice.value())).unwrap();
            let saved = Settings::parse(&text);
            assert_eq!(Choice::parse(saved.get(Key::SymbolModel).unwrap()).unwrap(), Some(choice));
            assert_eq!(saved.get(Key::OpenAiImageModel), Some("regular"));
            assert_eq!(saved.get(Key::ArtBackend), Some("openai"));
            assert_eq!(saved.get(Key::CodexModel), Some("chat"));
            let reset = Settings::parse(&Settings::edit(&text, Key::SymbolModel, None).unwrap());
            assert_eq!(Choice::parse(&resolve_in(Key::SymbolModel, &reset, |_| None).value).unwrap(), None);
        }
    }

    #[test]
    fn custom_ids_are_checked_and_never_treated_as_an_implicit_default() {
        for invalid in ["fal:", "codex:--flag", "claude:any", "fal:example/../endpoint", "mflux:foo bar", "openai"] {
            assert!(Choice::parse(invalid).is_err(), "{invalid}");
        }
        let choice = Choice::new(Provider::OpenAi, " test-model ").unwrap();
        let ids = Provider::OpenAi.models(Some(&choice));
        assert_eq!(ids.iter().filter(|s| *s == "test-model").count(), 1);
        assert!(settings::IMAGE_MODELS.iter().all(|id| ids.iter().any(|s| s == id)));
        assert!(!Provider::Fal.models(Some(&choice)).contains(&choice.model));
    }
}
