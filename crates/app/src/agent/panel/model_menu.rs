//! The header's model menu: "Codex · gpt-6.2-sol ▾" lists each installed
//! backend and its most common models ([`crate::agent::models`]), with
//! the rest and "Custom…" (to type any model id) under "More models", so
//! every backend fits without scrolling. A pick applies to the shown chat's next request and
//! is saved with the chat; it also becomes the default for new chats
//! (Settings ▸ Agent, `settings.toml`). An answer under way finishes with
//! the model it started with.
//!
//! Beside it, the reasoning effort ("xhigh ▾"): "Default" (shown as the
//! value it is, "xhigh (your Codex default)") and each of
//! [`models::EFFORTS`], picked and remembered the same way. The helper
//! has none, nor a `claude` too old for `--effort`.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::{Sizable as _, menu::PopupMenu};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::AgentPanel;
use super::header::menu_button;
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
                        let effort = this.current_choice().map(|choice| choice.effort).unwrap_or_default();
                        this.pick_model(Choice::new(engine, model).with_effort(effort), cx);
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

    /// The header's model button and its menu; `max` is its width when
    /// its label has to be cut, which the tooltip then says whole.
    pub(super) fn render_model_menu(
        &self,
        label: String,
        caret: bool,
        max: Option<Pixels>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let available = self.available();
        let current = self.current_choice();
        let this = cx.entity().downgrade();
        menu_button("agent-model", label.clone(), caret, max)
            .when(max.is_some(), |button| button.tooltip(label))
            .dropdown_menu(move |menu, window, cx| {
                model_items(menu, &available, current.as_ref(), this.clone(), window, cx)
            })
            .into_any_element()
    }

    /// Codex's configured reasoning effort, as last asked.
    pub(super) fn codex_effort(&self) -> Option<String> {
        self.models.as_ref().and_then(|models| models.codex_effort.clone())
    }

    /// The header's effort label ("xhigh"), when the shown chat's backend
    /// takes an effort.
    pub(super) fn effort_label(&self) -> Option<String> {
        let choice = self.current_choice()?;
        self.available().has_effort(choice.engine).then_some(())?;
        choice.effort_label(self.codex_effort().as_deref())
    }

    /// Uses reasoning `effort` (empty: the default) for the shown chat
    /// from its next request on, and as the default.
    pub(super) fn pick_effort(&mut self, effort: &str, cx: &mut Context<Self>) {
        let Some(choice) = self.current_choice() else { return };
        self.pick_model(choice.with_effort(effort), cx);
    }

    /// The header's reasoning effort button and its menu, if the shown
    /// chat's backend takes one ([`Self::effort_label`]).
    pub(super) fn render_effort_menu(
        &self,
        label: String,
        caret: bool,
        max: Option<Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let choice = self.current_choice()?;
        let entries = effort_entries(&choice, self.codex_effort().as_deref());
        let tip = match choice.effort.as_str() {
            "" => format!("Reasoning effort: {}", entries[0].label.trim_start_matches("Default: ")),
            effort => format!("Reasoning effort: {effort}"),
        };
        let this = cx.entity().downgrade();
        Some(
            menu_button("agent-effort", label, caret, max)
                .tooltip(tip)
                .dropdown_menu(move |mut menu, _, _| {
                    menu = menu.label("Reasoning effort");
                    for entry in &entries {
                        let (this, effort) = (this.clone(), entry.id.clone());
                        let item = crate::dropdown::choice(entry.label.clone(), entry.checked);
                        menu = menu.item(item.on_click(move |_, _, cx| {
                            this.update(cx, |this, cx| this.pick_effort(&effort, cx)).ok();
                        }));
                    }
                    menu
                })
                .into_any_element(),
        )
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

/// The models a backend shows at the top level: the most common ones
/// (Codex's default and its newest, Claude's aliases); the rest are under
/// "More models".
const TOP: usize = 4;

/// A model (or an effort) to pick in the menu.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    id: String,
    label: String,
    checked: bool,
}

/// The effort menu's entries: "Default: xhigh (your Codex default)" (id
/// "", [`models::default_effort_label`]) and each effort, the one `choice`
/// asks with ticked.
fn effort_entries(choice: &Choice, codex_config: Option<&str>) -> Vec<Entry> {
    let default = format!("Default: {}", models::default_effort_label(choice.engine, codex_config));
    std::iter::once((String::new(), default))
        .chain(models::EFFORTS.iter().map(|effort| (effort.to_string(), effort.to_string())))
        .map(|(id, label)| Entry { checked: id == choice.effort, id, label })
        .collect()
}

/// A backend's part of the menu.
#[derive(Debug, PartialEq)]
struct Section {
    engine: Engine,
    /// Shown at once, under the backend's heading.
    top: Vec<Entry>,
    /// Under "More models", before "Custom…".
    more: Vec<Entry>,
}

/// Each backend's part: its first [`TOP`] models ([`models::entries`],
/// Codex's default marked in it rather than listed twice) and the rest,
/// the current one ticked and shown at the top level wherever it is
/// (a custom model too).
fn sections(available: &Available, current: Option<&Choice>) -> Vec<Section> {
    available
        .engines
        .iter()
        .map(|(engine, list)| {
            let engine = *engine;
            let default = available.default_model(engine);
            let picked = current.filter(|choice| choice.engine == engine).map(|choice| match default {
                // The default model by name is the default entry.
                Some(default) if engine == Engine::Codex && choice.model == default => "",
                _ => choice.model.as_str(),
            });
            let mut entries: Vec<Entry> = match engine {
                Engine::Stub => {
                    vec![Entry { id: String::new(), label: "Canned answers, no AI".into(), checked: false }]
                }
                _ => models::entries(engine, list, default)
                    .into_iter()
                    .map(|model| Entry { id: model.id, label: model.label, checked: false })
                    .collect(),
            };
            if let Some(picked) = picked.filter(|model| !model.is_empty())
                && !entries.iter().any(|entry| entry.id == picked)
            {
                entries.push(Entry { id: picked.to_string(), label: picked.to_string(), checked: false });
            }
            for entry in &mut entries {
                entry.checked = picked == Some(entry.id.as_str());
            }
            let mut more = entries.split_off(entries.len().min(TOP));
            if let Some(ix) = more.iter().position(|entry| entry.checked) {
                entries.push(more.remove(ix));
            }
            Section { engine, top: entries, more }
        })
        .collect()
}

/// The menu: per backend a heading, its common models and "More models"
/// (the rest and "Custom…"), so every backend shows without scrolling.
fn model_items(
    mut menu: PopupMenu,
    available: &Available,
    current: Option<&Choice>,
    this: WeakEntity<AgentPanel>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    // A model picked keeps the effort picked.
    let effort = current.map(|choice| choice.effort.clone()).unwrap_or_default();
    let pick = |entry: &Entry, engine: Engine, this: &WeakEntity<AgentPanel>, effort: &str| {
        let (this, id, effort) = (this.clone(), entry.id.clone(), effort.to_string());
        crate::dropdown::choice(entry.label.clone(), entry.checked).on_click(move |_, _, cx| {
            let choice = Choice::new(engine, id.clone()).with_effort(effort.clone());
            this.update(cx, |this, cx| this.pick_model(choice, cx)).ok();
        })
    };
    for (n, section) in sections(available, current).into_iter().enumerate() {
        let engine = section.engine;
        if n > 0 {
            menu = menu.separator();
        }
        menu = menu.label(engine.label());
        for entry in &section.top {
            menu = menu.item(pick(entry, engine, &this, &effort));
        }
        if engine == Engine::Stub {
            continue;
        }
        let (this, effort) = (this.clone(), effort.clone());
        let label = if section.more.is_empty() { "Custom model" } else { "More models" };
        // Indented as far as the models' tick column (the submenu row has none).
        let label = format!("\u{2002}\u{2002}{label}");
        menu = menu.submenu(label, window, cx, move |mut menu, _, _| {
            for entry in &section.more {
                menu = menu.item(pick(entry, engine, &this, &effort));
            }
            if !section.more.is_empty() {
                menu = menu.separator();
            }
            let this = this.clone();
            menu.item(crate::dropdown::choice("Custom…", false).on_click(move |_, window, cx| {
                this.update(cx, |this, cx| this.open_custom(engine, window, cx)).ok();
            }))
            .max_h(px(420.))
            .scrollable(true)
        });
    }
    menu
}

#[cfg(test)]
mod tests {
    use super::{Available, Choice, Engine, Entry, Section, TOP, effort_entries, sections};
    use crate::agent::models::{CLAUDE_FALLBACK, CODEX_FALLBACK};

    fn available() -> Available {
        let mut available = Available::fallback(true, true);
        available.codex_default = Some("gpt-6.2-astra".into());
        available
    }

    fn labels(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|entry| entry.label.as_str()).collect()
    }

    #[test]
    fn each_backend_shows_its_common_models_and_keeps_the_rest_under_more() {
        let both = sections(&available(), None);
        assert_eq!(both.len(), 2);
        let (codex, claude) = (&both[0], &both[1]);
        assert_eq!(labels(&codex.top), ["gpt-6.2-astra (default)", "gpt-6.2-sol", "gpt-6.1-terra", "gpt-6.1-sol"]);
        // Codex's default is listed once, as the default entry.
        let all: Vec<&str> = labels(&codex.top).into_iter().chain(labels(&codex.more)).collect();
        assert_eq!(all.iter().filter(|label| label.contains("gpt-6.2-astra")).count(), 1);
        assert_eq!(all.len(), CODEX_FALLBACK.len());
        assert_eq!(claude.top.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["fable", "opus", "sonnet", "haiku"]);
        assert_eq!(claude.top.len() + claude.more.len(), CLAUDE_FALLBACK.len());
        assert!(both.iter().all(|section| section.top.len() <= TOP));
    }

    #[test]
    fn the_current_model_is_ticked_and_shown_at_the_top_level() {
        // Codex's default, by name or as "".
        for model in ["", "gpt-6.2-astra"] {
            let default = sections(&available(), Some(&Choice::new(Engine::Codex, model)));
            assert!(default[0].top[0].checked, "{model:?}");
            assert_eq!(default[0].top.iter().chain(&default[0].more).filter(|e| e.checked).count(), 1);
        }
        // A model from under "More models" comes up, ticked.
        let more = sections(&available(), Some(&Choice::new(Engine::Claude, "claude-haiku-5-5")));
        let last = more[1].top.last().unwrap();
        assert_eq!((last.id.as_str(), last.checked), ("claude-haiku-5-5", true));
        assert!(!more[1].more.iter().any(|entry| entry.id == "claude-haiku-5-5"));
        assert!(!more[0].top.iter().any(|entry| entry.checked), "the other backend's aren't ticked");
        // A custom model in use too.
        let custom = sections(&available(), Some(&Choice::new(Engine::Codex, "my-model")));
        assert!(custom[0].top.iter().any(|entry| entry.id == "my-model" && entry.checked));
    }

    #[test]
    fn the_helper_has_one_entry() {
        let helper = sections(&Available::fallback(false, false), None);
        assert_eq!(
            helper,
            [Section {
                engine: Engine::Stub,
                top: vec![Entry { id: String::new(), label: "Canned answers, no AI".into(), checked: false }],
                more: Vec::new()
            }]
        );
    }

    #[test]
    fn the_effort_menu_names_the_default_and_ticks_the_pick() {
        let codex = Choice::new(Engine::Codex, "");
        let entries = effort_entries(&codex, Some("high"));
        let default = Entry { id: String::new(), label: "Default: high (your Codex default)".into(), checked: true };
        assert_eq!(entries[0], default);
        let ids: Vec<&str> = entries[1..].iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(ids, ["low", "medium", "high", "xhigh", "max"]);
        assert_eq!(effort_entries(&codex, None)[0].label, "Default: xhigh (default)");
        let picked = effort_entries(&Choice::new(Engine::Claude, "opus").with_effort("max"), None);
        assert_eq!(picked[0].label, "Default: Claude's default");
        let ticked: Vec<&str> = picked.iter().filter(|entry| entry.checked).map(|entry| entry.id.as_str()).collect();
        assert_eq!(ticked, ["max"]);
        // The header shows the default as the value it is.
        assert_eq!(codex.effort_label(Some("high")).as_deref(), Some("high"));
        assert_eq!(codex.effort_label(None).as_deref(), Some("xhigh"));
        assert_eq!(Choice::new(Engine::Claude, "").effort_label(None).as_deref(), Some("default"));
        assert_eq!(Choice::new(Engine::Stub, "").effort_label(None), None);
    }
}
