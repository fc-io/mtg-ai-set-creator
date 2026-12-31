//! The same checked menu and custom ID field as the agent sidebar, but
//! only for image-capable providers. Nothing here changes the chat.
use super::*;
use crate::art::symbol_model::{Choice, Provider};
use crate::card_tab::ArtBackendInfo;
use crate::{
    ai_gate, dropdown,
    settings::{self, Key},
    theme, ui,
};
use gpui_kit::component::{
    Sizable as _,
    button::Button,
    input::{Input, InputEvent},
    menu::DropdownMenu as _,
};

pub(super) struct Custom {
    provider: Provider,
    input: Entity<InputState>,
    _subscription: Subscription,
}

impl SymbolView {
    pub(super) fn refresh_models(&mut self, cx: &mut Context<Self>) {
        if card::magic_set::managed::is_original(&self.root) {
            return;
        }
        let task = cx.background_spawn(async { Provider::connected() });
        self.detecting = Some(cx.spawn(async move |this, cx| {
            let providers = task.await;
            this.update(cx, |v, cx| {
                v.providers = providers;
                cx.notify();
            })
            .ok();
        }));
    }

    pub(super) fn model_label(cx: &App) -> String {
        match Choice::current() {
            Ok(Some(choice)) => choice.label(),
            Err(_) => "Invalid model — choose another".into(),
            Ok(None) => match cx.try_global::<ArtBackendInfo>() {
                Some(info) if info.name.as_ref() == crate::art::placeholder::NAME => "No image model connected".into(),
                Some(info) => info.model_line.to_string(),
                None => "Art default".into(),
            },
        }
    }

    fn pick(&mut self, choice: Option<Choice>, cx: &mut Context<Self>) {
        if settings::resolve(Key::SymbolModel).source == settings::Source::Env {
            self.message = Some(("MTG_SYMBOL_MODEL overrides the saved selection.".into(), true));
            cx.notify();
            return;
        }
        let value = choice.map(|c| c.value());
        if let Err(err) = settings::set(Key::SymbolModel, value.as_deref()) {
            self.fail(err, cx);
            return;
        }
        self.custom = None;
        self.message = None;
        settings::watch::changed(cx);
        cx.notify();
    }

    fn accept_custom(&mut self, cx: &mut Context<Self>) {
        let Some(custom) = &self.custom else { return };
        match Choice::new(custom.provider, &custom.input.read(cx).value()) {
            Ok(choice) => self.pick(Some(choice), cx),
            Err(err) => self.fail(err, cx),
        }
    }

    fn custom_id(&mut self, provider: Provider, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            let mut field = InputState::new(window, cx).placeholder(format!("{} model ID", provider.label()));
            if let Ok(Some(choice)) = Choice::current()
                && choice.provider == provider
            {
                field.set_value(choice.model, window, cx);
            }
            field
        });
        let sub = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.accept_custom(cx);
            }
        });
        input.update(cx, |field, cx| field.focus(window, cx));
        self.custom = Some(Custom { provider, input, _subscription: sub });
        cx.notify();
    }

    pub(super) fn model_row(&self, cx: &mut Context<Self>) -> Div {
        let mut row = ui::row().child(div().text_size(theme::TEXT_UI_SM_SIZE).child("Model"));
        if let Some(custom) = &self.custom {
            return row
                .child(custom.provider.label())
                .child(div().flex_1().min_w_0().child(Input::new(&custom.input)))
                .child(
                    ui::small_button("symbol-use-model", "Use model", cx)
                        .on_click(cx.listener(|this, _, _, cx| this.accept_custom(cx))),
                )
                .child(ui::small_button("symbol-cancel-model", "Cancel", cx).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.custom = None;
                        this.message = None;
                        cx.notify();
                    },
                )));
        }
        let label = Self::model_label(cx);
        if settings::resolve(Key::SymbolModel).source == settings::Source::Env {
            return row.child(label).child(ui::note("Set by MTG_SYMBOL_MODEL", cx));
        }
        let providers = self.providers.clone();
        let current = Choice::current();
        let reset = current.as_ref().is_ok_and(Option::is_none);
        let current = current.ok().flatten();
        let this = cx.entity().downgrade();
        let button = Button::new("symbol-model")
            .label(label.clone())
            .small()
            .outline()
            .dropdown_caret(true)
            .debug_selector(|| "symbol-model".into())
            .tooltip(label)
            .dropdown_menu(move |mut menu, _, _| {
                let view = this.clone();
                menu = menu.item(
                    dropdown::tagged_choice("Use art default", reset, || "symbol-model-default".into()).on_click(
                        move |_, _, cx| {
                            view.update(cx, |v, cx| v.pick(None, cx)).ok();
                        },
                    ),
                );
                for &provider in &providers {
                    menu = menu.separator().label(provider.label());
                    for id in provider.models(current.as_ref()) {
                        let Ok(choice) = Choice::new(provider, &id) else { continue };
                        let checked = current.as_ref() == Some(&choice);
                        let selector = format!("symbol-model {}", choice.value());
                        let view = this.clone();
                        menu = menu.item(dropdown::tagged_choice(id, checked, move || selector.clone()).on_click(
                            move |_, _, cx| {
                                view.update(cx, |v, cx| v.pick(Some(choice.clone()), cx)).ok();
                            },
                        ));
                    }
                    let view = this.clone();
                    menu = menu.item(dropdown::choice("Custom…", false).on_click(move |_, window, cx| {
                        view.update(cx, |v, cx| v.custom_id(provider, window, cx)).ok();
                    }));
                }
                menu.separator()
                    .item(
                        dropdown::choice("Set Up AI…", false).on_click(|_, window, cx| ai_gate::open_setup(window, cx)),
                    )
                    .max_h(px(380.))
                    .scrollable(true)
            });
        row = row.child(button);
        let note = match Choice::current() {
            Ok(Some(c)) if !self.providers.contains(&c.provider) => {
                "Provider unavailable · choose another model or Set Up AI."
            }
            Ok(Some(c)) if c.provider == Provider::Codex => "Calls the Codex image tool. Only for set symbols.",
            Ok(Some(_)) => "Only for set symbols.",
            Ok(None) if ai_gate::hint(ai_gate::Need::Image, cx).is_some() => {
                "Set up AI or make a geometric design offline."
            }
            _ => "Using the art default.",
        };
        row.child(ui::note(note, cx))
    }

    pub(super) fn generate_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let button = ui::small_button("symbol-generate", "✦ Generate symbol", cx)
            .debug_selector(|| "symbol-generate".into())
            .border_color(theme::colors(cx).border_focused);
        let click = cx.listener(|this, _, _, cx| this.request(cx));
        match Choice::current() {
            Ok(None) => ai_gate::gate(button, ai_gate::Need::Image, cx, click),
            Ok(Some(choice)) if !self.providers.contains(&choice.provider) => {
                ai_gate::lock(button, ai_gate::IMAGE_HINT)
            }
            Err(_) => ai_gate::lock(button, "Select a valid image model first."),
            Ok(Some(_)) => button.on_click(click),
        }
    }
}
