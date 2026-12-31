//! Card art uses the app's Art settings, not the current chat's model.
//! The provider list and model presets are shared with set symbols.
use super::{ArtBackendName, CardTab};
use crate::art::model_line::Kind;
use crate::art::symbol_model::{Choice, Provider};
use crate::settings::{self, Key};
use crate::{ai_gate, dropdown, theme};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub(crate) struct ArtProviders(pub Vec<Provider>);
impl Global for ArtProviders {}

#[derive(Default)]
pub(super) struct ModelMenu {
    custom: Option<(Provider, Entity<InputState>, Subscription)>,
    error: Option<SharedString>,
}

fn active_provider(cx: &App) -> Option<Provider> {
    match Kind::of(&cx.try_global::<ArtBackendName>()?.0) {
        Kind::Codex => Some(Provider::Codex),
        Kind::OpenAi => Some(Provider::OpenAi),
        Kind::Fal => Some(Provider::Fal),
        Kind::Mflux => Some(Provider::Mflux),
        Kind::Other => None,
    }
}

fn override_hint(key: Key) -> Option<String> {
    (settings::resolve(key).source == settings::Source::Env).then(|| format!("Set by {}", key.env()))
}

impl CardTab {
    fn set_art_option(&mut self, key: Key, value: Option<&str>, cx: &mut Context<Self>) {
        let result =
            if let Some(hint) = override_hint(key) { Err(anyhow::anyhow!(hint)) } else { settings::set(key, value) };
        match result {
            Ok(()) => {
                self.art_model = ModelMenu::default();
                settings::watch::changed(cx);
            }
            Err(err) => self.art_model.error = Some(format!("{err:#}").into()),
        }
        cx.notify();
    }

    fn custom_art_model(&mut self, provider: Provider, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            let mut field = InputState::new(window, cx).placeholder("Model ID");
            field.set_value(settings::get(provider.key()), window, cx);
            field
        });
        let sub = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.accept_art_model(cx);
            }
        });
        input.update(cx, |field, cx| field.focus(window, cx));
        self.art_model = ModelMenu { custom: Some((provider, input, sub)), error: None };
        cx.notify();
    }

    fn accept_art_model(&mut self, cx: &mut Context<Self>) {
        let Some((provider, input, _)) = &self.art_model.custom else { return };
        match Choice::new(*provider, &input.read(cx).value()) {
            Ok(choice) => self.set_art_option(choice.provider.key(), Some(&choice.model), cx),
            Err(err) => {
                self.art_model.error = Some(err.to_string().into());
                cx.notify();
            }
        }
    }

    fn art_provider_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut providers = cx.try_global::<ArtProviders>().map(|p| p.0.clone()).unwrap_or_default();
        if let Some(active) = active_provider(cx).filter(|p| !providers.contains(p)) {
            providers.push(active);
        }
        let wanted = settings::get(Key::ArtBackend).to_ascii_lowercase();
        let automatic = wanted == "auto" || wanted.is_empty();
        let label = match (automatic, active_provider(cx)) {
            (true, Some(p)) => format!("{} (auto)", p.label()),
            (true, None) => "Provider: Automatic".into(),
            (false, _) => Provider::ALL
                .into_iter()
                .find(|p| p.id() == wanted)
                .map_or_else(|| "None".to_owned(), |p| p.label().to_owned()),
        };
        let locked = override_hint(Key::ArtBackend);
        let this = cx.weak_entity();
        Button::new("card-art-provider")
            .debug_selector(|| "card-art-provider".into())
            .label(label)
            .outline()
            .small()
            .dropdown_caret(true)
            .disabled(locked.is_some())
            .tooltip(locked.unwrap_or_else(|| "Image provider for card art in all sets".into()))
            .dropdown_menu(move |mut menu, _, _| {
                let tab = this.clone();
                menu = menu.item(dropdown::choice("Automatic", automatic).on_click(move |_, _, cx| {
                    tab.update(cx, |tab, cx| tab.set_art_option(Key::ArtBackend, None, cx)).ok();
                }));
                for &provider in &providers {
                    let tab = this.clone();
                    menu = menu.item(
                        dropdown::tagged_choice(provider.label(), provider.id() == wanted, move || {
                            format!("card-art-provider-{}", provider.id())
                        })
                        .on_click(move |_, _, cx| {
                            tab.update(cx, |tab, cx| tab.set_art_option(Key::ArtBackend, Some(provider.id()), cx)).ok();
                        }),
                    );
                }
                menu.separator().item(
                    dropdown::choice("Set Up AI…", false).on_click(|_, window, cx| ai_gate::open_setup(window, cx)),
                )
            })
    }

    pub(super) fn art_model_menus(&self, cx: &mut Context<Self>) -> Div {
        let row = div().flex().flex_col().gap_1().px_2().pb_1().child(self.art_provider_button(cx));
        let row = if let Some((_, field, _)) = &self.art_model.custom {
            row.child(Input::new(field).small()).child(
                div()
                    .flex()
                    .gap_1()
                    .child(
                        Button::new("art-model-use")
                            .small()
                            .label("Use model")
                            .on_click(cx.listener(|this, _, _, cx| this.accept_art_model(cx))),
                    )
                    .child(Button::new("art-model-cancel").small().label("Cancel").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.art_model = ModelMenu::default();
                            cx.notify();
                        },
                    ))),
            )
        } else if let Some(provider) = active_provider(cx) {
            let key = provider.key();
            let current = settings::get(key);
            let name = if current.is_empty() { "Codex default" } else { &current };
            let locked = override_hint(key);
            let this = cx.weak_entity();
            row.child(
                Button::new("card-art-model")
                    .debug_selector(|| "card-art-model".into())
                    .label(name.to_owned())
                    .outline()
                    .small()
                    .dropdown_caret(true)
                    .disabled(locked.is_some())
                    .tooltip(locked.unwrap_or_else(|| format!("{} · {name}", provider.label())))
                    .dropdown_menu(move |mut menu, _, _| {
                        if provider == Provider::Codex {
                            let tab = this.clone();
                            menu = menu.item(dropdown::choice("Codex default", current.is_empty()).on_click(
                                move |_, _, cx| {
                                    tab.update(cx, |tab, cx| tab.set_art_option(key, None, cx)).ok();
                                },
                            ));
                        }
                        for model in provider.models(None) {
                            let tab = this.clone();
                            let tag = format!("card-art-model-{model}");
                            menu = menu.item(
                                dropdown::tagged_choice(model.clone(), model == current, move || tag.clone()).on_click(
                                    move |_, _, cx| {
                                        tab.update(cx, |tab, cx| tab.set_art_option(key, Some(&model), cx)).ok();
                                    },
                                ),
                            );
                        }
                        let tab = this.clone();
                        menu.separator()
                            .item(dropdown::tagged_choice("Custom…", false, || "card-art-custom".into()).on_click(
                                move |_, window, cx| {
                                    tab.update(cx, |tab, cx| tab.custom_art_model(provider, window, cx)).ok();
                                },
                            ))
                            .max_h(px(360.))
                            .scrollable(true)
                    }),
            )
        } else {
            let label =
                if cx.has_global::<ArtBackendName>() { "No image model connected" } else { "Checking image models…" };
            row.child(
                Button::new("card-art-model")
                    .label(label)
                    .outline()
                    .small()
                    .disabled(true)
                    .tooltip(ai_gate::IMAGE_HINT),
            )
        };
        row.when_some(self.art_model.error.clone(), |row, err| {
            row.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(theme::colors(cx).error).child(err))
        })
    }
}
