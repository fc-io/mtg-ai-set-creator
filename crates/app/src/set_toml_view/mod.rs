//! `set.toml`'s Preview: what the file holds that a person edits, each
//! edited in place ([`render`]): the name, code and description, the
//! default art style (a picker over the set's styles), the set symbol
//! (shown, and opened to change it), the collector line's copyright and
//! language, and the draft archetypes. Nothing computed (the goals have
//! `goals.toml`'s page; the stats and skeleton are on the set page).
//!
//! It follows the tab's text as it parses; while it doesn't, the error
//! shows over the last values that did, and nothing is written. Field
//! edits save themselves 500 ms after the last keystroke (and on Enter or
//! leaving the field), into the text with only their lines changed
//! ([`card::set_edit`]), which the tab takes ([`SetTomlEvent::Write`]) and
//! saves. Settings it doesn't show stay as they are, counted in a note
//! that links to the TOML view.

mod render;

use std::path::{Path, PathBuf};
use std::time::Duration;

use card::SetMeta;
use card::set_edit::{self, ArchetypeField, SetField};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;

const AUTOSAVE_DELAY: Duration = Duration::from_millis(500);

pub enum SetTomlEvent {
    /// The file's text with an edit made.
    Write(String),
    /// Switch the tab to its TOML.
    ShowToml,
    /// Open this file (the set symbol) in a tab.
    Open(PathBuf),
}

/// The fields of the settings shown as text.
struct Inputs {
    name: Entity<InputState>,
    code: Entity<InputState>,
    description: Entity<TextareaState>,
    copyright: Entity<InputState>,
    symbol: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

/// An archetype's name and description fields.
struct ArchetypeRow {
    name: Entity<InputState>,
    description: Entity<TextareaState>,
    _subscriptions: [Subscription; 2],
}

pub struct SetTomlView {
    root: PathBuf,
    /// The file's text as last given or written.
    text: String,
    /// Its settings as they last parsed.
    set: SetMeta,
    /// Why the text doesn't parse now, if it doesn't.
    error: Option<String>,
    /// Its top-level settings the page doesn't show.
    other: Vec<String>,
    inputs: Option<Inputs>,
    archetypes: Vec<ArchetypeRow>,
    save_task: Option<Task<()>>,
    /// The styles the art style picker offers: the window's set's, kept
    /// by the tab from its project ([`Self::set_art_styles`]).
    art_styles: crate::card_tab::ArtStyleChoices,
}

impl EventEmitter<SetTomlEvent> for SetTomlView {}

impl SetTomlView {
    pub fn new(root: &Path, text: &str) -> Self {
        let mut view = Self {
            root: root.to_path_buf(),
            text: String::new(),
            set: SetMeta::default(),
            error: None,
            other: Vec::new(),
            inputs: None,
            archetypes: Vec::new(),
            save_task: None,
            art_styles: crate::card_tab::ArtStyleChoices::read(root),
        };
        view.take_text(text);
        view
    }

    /// Reads `text`: its settings when it parses, else the error (the
    /// last settings kept).
    fn take_text(&mut self, text: &str) {
        self.text = text.to_string();
        match SetMeta::from_toml(text) {
            Ok(set) => {
                self.set = set;
                self.error = None;
                self.other = set_edit::other_keys(text);
            }
            Err(err) => self.error = Some(err.message().trim().to_string()),
        }
    }

    /// Takes the tab's text (an outside change, the TOML view's edit):
    /// the fields that show something else follow.
    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if text == self.text {
            return;
        }
        self.save_task = None;
        self.take_text(text);
        self.show(window, cx);
        cx.notify();
    }

    /// The symbol override's value, `symbol = "…"`.
    fn symbol(&self) -> &str {
        self.set.extra.get("symbol").and_then(|value| value.as_str()).unwrap_or_default()
    }

    /// Whether `set.toml` names a symbol of its own.
    fn has_symbol_line(&self) -> bool {
        self.set.extra.contains_key("symbol")
    }

    fn value(&self, field: SetField) -> &str {
        match field {
            SetField::Name => &self.set.name,
            SetField::Code => &self.set.code,
            SetField::Description => &self.set.description,
            SetField::ArtStyle => &self.set.art_style,
            SetField::Copyright => &self.set.copyright,
            SetField::Language => &self.set.language,
            SetField::Symbol => self.symbol(),
        }
    }

    /// Makes the fields, the first time it draws, and an archetype's row
    /// for each archetype.
    fn sync_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inputs.is_none() {
            let mut subscriptions = Vec::new();
            let mut input = |value: &str, placeholder: &str, window: &mut Window, cx: &mut Context<Self>| {
                let (value, placeholder) = (value.to_string(), placeholder.to_string());
                let state = cx.new(|cx| {
                    let mut state = InputState::new(window, cx).placeholder(placeholder);
                    state.set_value(value, window, cx);
                    state
                });
                subscriptions.push(cx.subscribe(&state, |this, _, event: &InputEvent, cx| this.field_event(event, cx)));
                state
            };
            let name = input(&self.set.name, "The set's name", window, cx);
            let code = input(&self.set.code, "SMP", window, cx);
            let copyright = input(&self.set.copyright, "™ & © 2026 … (none if left empty)", window, cx);
            let symbol = input(self.symbol(), "symbols/alt.svg", window, cx);
            let description = cx.new(|cx| {
                let mut state = TextareaState::new(window, cx).placeholder("What the set is about").auto_grow(2, 8);
                state.set_value(self.set.description.clone(), window, cx);
                state
            });
            subscriptions
                .push(cx.subscribe(&description, |this, _, event: &InputEvent, cx| this.field_event(event, cx)));
            self.inputs = Some(Inputs { name, code, description, copyright, symbol, _subscriptions: subscriptions });
        }
        if self.archetypes.len() != self.set.archetypes.len() {
            self.archetypes = self
                .set
                .archetypes
                .iter()
                .map(|archetype| {
                    let name = cx.new(|cx| {
                        let mut state = InputState::new(window, cx).placeholder("Name");
                        state.set_value(archetype.name.clone(), window, cx);
                        state
                    });
                    let description = cx.new(|cx| {
                        let mut state = TextareaState::new(window, cx).placeholder("How it plays").auto_grow(1, 6);
                        state.set_value(archetype.description.clone(), window, cx);
                        state
                    });
                    let on_event =
                        |this: &mut Self, event: &InputEvent, cx: &mut Context<Self>| this.field_event(event, cx);
                    let subscriptions = [
                        cx.subscribe(&name, move |this, _, event: &InputEvent, cx| on_event(this, event, cx)),
                        cx.subscribe(&description, move |this, _, event: &InputEvent, cx| on_event(this, event, cx)),
                    ];
                    ArchetypeRow { name, description, _subscriptions: subscriptions }
                })
                .collect();
        }
    }

    /// Puts the settings in the fields that show something else.
    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        fn set_input(input: &Entity<InputState>, value: &str, window: &mut Window, cx: &mut App) {
            if input.read(cx).value().trim() != value.trim() {
                input.update(cx, |state, cx| state.set_value(value.to_string(), window, cx));
            }
        }
        fn set_area(area: &Entity<TextareaState>, value: &str, window: &mut Window, cx: &mut App) {
            if area.read(cx).value().trim() != value.trim() {
                area.update(cx, |state, cx| state.set_value(value.to_string(), window, cx));
            }
        }
        if let Some(inputs) = &self.inputs {
            set_input(&inputs.name, &self.set.name, window, cx);
            set_input(&inputs.code, &self.set.code, window, cx);
            set_area(&inputs.description, &self.set.description, window, cx);
            set_input(&inputs.copyright, &self.set.copyright, window, cx);
            set_input(&inputs.symbol, self.symbol(), window, cx);
        }
        if self.archetypes.len() == self.set.archetypes.len() {
            for (row, archetype) in self.archetypes.iter().zip(&self.set.archetypes) {
                set_input(&row.name, &archetype.name, window, cx);
                set_area(&row.description, &archetype.description, window, cx);
            }
        } else {
            // Made again for the new count when it next draws.
            self.archetypes.clear();
        }
    }

    fn field_event(&mut self, event: &InputEvent, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => self.schedule_save(cx),
            InputEvent::Blur | InputEvent::PressEnter { .. } => self.write_now(cx),
            _ => {}
        }
    }

    fn schedule_save(&mut self, cx: &mut Context<Self>) {
        self.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AUTOSAVE_DELAY).await;
            this.update(cx, |this, cx| this.write_now(cx)).ok();
        }));
    }

    /// The text with every field that differs from the settings written.
    fn edited_text(&self, cx: &App) -> String {
        let mut text = self.text.clone();
        if let Some(inputs) = &self.inputs {
            let mut fields = vec![
                (SetField::Name, inputs.name.read(cx).value().to_string()),
                (SetField::Code, inputs.code.read(cx).value().to_string()),
                (SetField::Description, inputs.description.read(cx).value().to_string()),
                (SetField::Copyright, inputs.copyright.read(cx).value().to_string()),
            ];
            if self.has_symbol_line() {
                fields.push((SetField::Symbol, inputs.symbol.read(cx).value().to_string()));
            }
            for (field, value) in fields {
                if value.trim() != self.value(field).trim() {
                    text = set_edit::with_field(&text, field, &value).unwrap_or(text);
                }
            }
        }
        if self.archetypes.len() == self.set.archetypes.len() {
            for (ix, (row, archetype)) in self.archetypes.iter().zip(&self.set.archetypes).enumerate() {
                let name = row.name.read(cx).value().to_string();
                if name.trim() != archetype.name.trim() {
                    text = set_edit::with_archetype_field(&text, ix, ArchetypeField::Name, &name).unwrap_or(text);
                }
                let description = row.description.read(cx).value().to_string();
                if description.trim() != archetype.description.trim() {
                    text = set_edit::with_archetype_field(&text, ix, ArchetypeField::Description, &description)
                        .unwrap_or(text);
                }
            }
        }
        text
    }

    /// Writes the fields' edits, if any, into the text for the tab.
    pub(crate) fn write_now(&mut self, cx: &mut Context<Self>) {
        self.save_task = None;
        if self.error.is_some() {
            return;
        }
        let text = self.edited_text(cx);
        self.write(text, cx);
    }

    fn write(&mut self, text: String, cx: &mut Context<Self>) {
        if text == self.text {
            return;
        }
        self.take_text(&text);
        cx.emit(SetTomlEvent::Write(text));
        cx.notify();
    }

    /// An edit of its own (a picker, an archetype added or removed), after
    /// the fields' pending edits.
    fn apply(&mut self, edit: impl FnOnce(&str) -> anyhow::Result<String>, cx: &mut Context<Self>) {
        self.write_now(cx);
        if self.error.is_some() {
            return;
        }
        if let Ok(text) = edit(&self.text) {
            self.write(text, cx);
        }
    }

    /// Sets the set's language (`sv`; "" for English, which takes the
    /// line out).
    pub(crate) fn pick_language(&mut self, code: &str, cx: &mut Context<Self>) {
        let code = if card::lang::is_english(code) { "" } else { code };
        self.apply(|text| set_edit::with_field(text, SetField::Language, code), cx);
    }

    pub(crate) fn pick_art_style(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.apply(|text| set_edit::with_field(text, SetField::ArtStyle, id.as_deref().unwrap_or_default()), cx);
    }

    pub(crate) fn set_pair(&mut self, ix: usize, pair: &str, cx: &mut Context<Self>) {
        self.apply(|text| set_edit::with_archetype_field(text, ix, ArchetypeField::Pair, pair), cx);
    }

    pub(crate) fn add_archetype(&mut self, cx: &mut Context<Self>) {
        let pair = set_edit::free_pair(&self.set.archetypes);
        self.apply(|text| set_edit::with_archetype_added(text, pair), cx);
    }

    pub(crate) fn remove_archetype(&mut self, ix: usize, cx: &mut Context<Self>) {
        // Its fields go with it: made again for the new count.
        self.apply(|text| set_edit::with_archetype_removed(text, ix), cx);
        self.archetypes.clear();
    }
}

impl SetTomlView {
    /// The styles the art style picker offers: this window's set's.
    pub(crate) fn art_style_choices(&self) -> crate::card_tab::ArtStyleChoices {
        self.art_styles.clone()
    }

    /// The set's styles, as the window's project has them now.
    pub fn set_art_styles(&mut self, choices: crate::card_tab::ArtStyleChoices) {
        self.art_styles = choices;
    }
}

#[cfg(test)]
impl SetTomlView {
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn settings(&self) -> &SetMeta {
        &self.set
    }

    pub fn other_settings(&self) -> &[String] {
        &self.other
    }

    /// Types `value` into the name field, as a person would.
    pub fn type_name(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_inputs(window, cx);
        if let Some(inputs) = &self.inputs {
            inputs.name.update(cx, |state, cx| state.set_value(value.to_string(), window, cx));
        }
    }

    /// The name field's value.
    pub fn name_field(&self, cx: &App) -> Option<String> {
        self.inputs.as_ref().map(|inputs| inputs.name.read(cx).value().to_string())
    }
}

impl Render for SetTomlView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_inputs(window, cx);
        self.render_page(cx)
    }
}
