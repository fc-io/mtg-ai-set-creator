//! The header's model menu: "Codex · gpt-6.2-sol ▾" lists each installed
//! backend and its models ([`crate::agent::models`]), with "Custom…" to
//! type any model id. A pick applies to the shown chat's next request and
//! is saved with the chat; it also becomes the default for new chats
//! (Settings ▸ Agent, `settings.toml`). An answer under way finishes with
//! the model it started with.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::{Sizable as _, menu::PopupMenu};
use gpui_kit::*;

use super::AgentPanel;
use crate::agent::models::{self, Available, Choice, Engine};
use crate::theme;

/// The model id typed after "Custom…".
pub(super) struct Custom {
    pub(super) engine: Engine,
    pub(super) input: Entity<InputState>,
    _subscription: Subscription,
}

impl AgentPanel {
    /// What the shown chat asks with: its own pick, else the default.
    pub(super) fn current_choice(&self) -> Option<Choice> {
        self.chat.choice.clone().or_else(|| self.default_choice.clone())
    }

    /// The backends and models the menu lists.
    fn available(&self) -> Available {
        self.models.clone().unwrap_or_else(|| {
            let codex = crate::agent::codex_cli::find_codex().is_some();
            let claude = crate::agent::claude_cli::find_claude().is_some();
            Available::fallback(codex, claude)
        })
    }

    /// The header's label: "Codex · gpt-6.2-sol", or the backend's name
    /// when the panel has no choice to show (a test's backend).
    pub(super) fn model_label(&self) -> String {
        match self.current_choice() {
            Some(choice) => {
                let default = self.models.as_ref().and_then(|models| models.default_model(choice.engine));
                choice.label(default)
            }
            None => self.backend.name().to_string(),
        }
    }

    /// Uses `choice` for the shown chat from its next request on, and as
    /// the default for new chats.
    pub(super) fn pick_model(&mut self, choice: Choice, cx: &mut Context<Self>) {
        self.custom = None;
        self.chat.choice = Some(choice.clone());
        if self.chat.id.is_some() {
            self.save_chat();
        }
        if let Err(err) = models::save_default(&choice) {
            // Tests have no settings file; the chat keeps its pick anyway.
            if !cfg!(test) {
                eprintln!("couldn't save the agent model: {err:#}");
            }
        }
        self.default_choice = Some(choice);
        crate::settings::watch::changed(cx);
        cx.notify();
    }

    /// Shows the field for a model id of `engine`'s.
    pub(super) fn open_custom(&mut self, engine: Engine, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.current_choice().filter(|choice| choice.engine == engine).map(|choice| choice.model);
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder(format!("A {} model id", engine.short()));
            state.set_value(current.unwrap_or_default(), window, cx);
            state
        });
        let subscription =
            cx.subscribe_in(&input, window, move |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    let model = input.read(cx).value().trim().to_string();
                    if !model.is_empty() {
                        this.pick_model(Choice::new(engine, model), cx);
                    }
                    this.focus(window, cx);
                }
                InputEvent::Blur => {
                    this.custom = None;
                    cx.notify();
                }
                _ => {}
            });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.custom = Some(Custom { engine, input, _subscription: subscription });
        cx.notify();
    }

    /// The header's model button and its menu.
    pub(super) fn render_model_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let available = self.available();
        let current = self.current_choice();
        let this = cx.entity().downgrade();
        Button::new("agent-model")
            .label(self.model_label())
            .ghost()
            .xsmall()
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| model_items(menu, &available, current.as_ref(), this.clone()))
            .into_any_element()
    }

    /// The row under the header to type a custom model id in.
    pub(super) fn render_custom(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let custom = self.custom.as_ref()?;
        let colors = theme::colors(cx);
        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_3()
                .py_1()
                .border_b_1()
                .border_color(colors.border_variant)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text_muted)
                .child(format!("{} model:", custom.engine.label()))
                .child(div().flex_1().child(Input::new(&custom.input).xsmall()))
                .child(format!("{} uses it", crate::keys::label("enter")))
                .into_any_element(),
        )
    }
}

/// The menu: per backend a heading, its default (Codex's configured one),
/// its models and "Custom…"; the current one ticked.
fn model_items(
    mut menu: PopupMenu,
    available: &Available,
    current: Option<&Choice>,
    this: WeakEntity<AgentPanel>,
) -> PopupMenu {
    for (n, (engine, list)) in available.engines.iter().enumerate() {
        let engine = *engine;
        if n > 0 {
            menu = menu.separator();
        }
        menu = menu.label(engine.label());
        let is = |model: &str| current.is_some_and(|c| c.engine == engine && c.model == model);
        let mut entries: Vec<(String, String)> = Vec::new();
        match engine {
            Engine::Stub => entries.push((String::new(), "Canned answers, no AI".into())),
            Engine::Codex => {
                let default = available.default_model(engine).map_or("Default".into(), |m| format!("Default ({m})"));
                entries.push((String::new(), default));
            }
            Engine::Claude => {}
        }
        entries.extend(list.iter().map(|model| (model.id.clone(), model.label.clone())));
        // A custom model in use shows too, ticked.
        if let Some(current) = current.filter(|c| c.engine == engine && !c.model.is_empty())
            && !entries.iter().any(|(id, _)| *id == current.model)
        {
            entries.push((current.model.clone(), current.model.clone()));
        }
        for (id, label) in entries {
            let this = this.clone();
            let checked = is(&id);
            menu = menu.item(crate::dropdown::choice(label, checked).on_click(move |_, _, cx| {
                let choice = Choice::new(engine, id.clone());
                this.update(cx, |this, cx| this.pick_model(choice, cx)).ok();
            }));
        }
        if engine != Engine::Stub {
            let this = this.clone();
            menu = menu.item(crate::dropdown::choice("Custom…", false).on_click(move |_, window, cx| {
                this.update(cx, |this, cx| this.open_custom(engine, window, cx)).ok();
            }));
        }
    }
    menu.max_h(px(420.)).scrollable(true)
}
