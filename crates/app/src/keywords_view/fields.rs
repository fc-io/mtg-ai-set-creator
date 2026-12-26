//! The selected keyword's fields, edited in place: name, how it's written,
//! reminder text, the example card's rules text and whether cards get the
//! reminder drawn. Edits save themselves 500 ms after the last keystroke
//! (and when another keyword is shown), into the file's text with the
//! rest of it as it was ([`card::keywords::files::with_fields`]). The
//! name is the exception: it changes on Enter or leaving the field, and
//! renames the keyword on the set's cards too ([`KeywordsEvent::Rename`]).
//! The file's `rules` note isn't shown (the agent's prompt has it).

use std::time::Duration;

use card::keywords::Keyword;
use card::keywords::files as keyword_files;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;

use super::{KeywordsEvent, KeywordsView};

const AUTOSAVE_DELAY: Duration = Duration::from_millis(500);

pub(super) struct Fields {
    /// The keyword they edit.
    pub id: String,
    pub name: Entity<InputState>,
    pub pattern: Entity<InputState>,
    pub reminder: Entity<TextareaState>,
    pub example: Entity<TextareaState>,
    pub auto_reminder: bool,
    _subscriptions: Vec<Subscription>,
}

impl Fields {
    pub fn focus_name(&self, window: &mut Window, cx: &mut App) {
        self.name.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
    }

    /// The keyword as the fields say, over `base` (its other fields, and
    /// its name: that changes by [`KeywordsView::commit_name`]).
    fn keyword(&self, base: &Keyword, cx: &App) -> Keyword {
        Keyword {
            pattern: self.pattern.read(cx).value().trim().to_string(),
            reminder: self.reminder.read(cx).value().trim().to_string(),
            example: self.example.read(cx).value().trim().to_string(),
            auto_reminder: self.auto_reminder,
            ..base.clone()
        }
    }

    /// Puts `keyword`'s values in the fields that show something else.
    fn show(&mut self, keyword: &Keyword, window: &mut Window, cx: &mut App) {
        let set_input = |input: &Entity<InputState>, value: &str, window: &mut Window, cx: &mut App| {
            if input.read(cx).value().trim() != value.trim() {
                input.update(cx, |state, cx| state.set_value(value.to_string(), window, cx));
            }
        };
        let set_area = |area: &Entity<TextareaState>, value: &str, window: &mut Window, cx: &mut App| {
            if area.read(cx).value().trim() != value.trim() {
                area.update(cx, |state, cx| state.set_value(value.to_string(), window, cx));
            }
        };
        set_input(&self.name, &keyword.name, window, cx);
        set_input(&self.pattern, &keyword.pattern, window, cx);
        set_area(&self.reminder, &keyword.reminder, window, cx);
        set_area(&self.example, &keyword.example, window, cx);
        self.auto_reminder = keyword.auto_reminder;
    }
}

impl KeywordsView {
    /// Makes the fields for the selected keyword, or shows its values in
    /// them (when the file changed outside them).
    pub(super) fn sync_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.selected_entry().filter(|entry| entry.error.is_none()).cloned() else {
            self.fields = None;
            return;
        };
        if let Some(fields) = self.fields.as_mut().filter(|fields| fields.id == entry.id) {
            fields.show(&entry.keyword, window, cx);
            return;
        }
        let keyword = &entry.keyword;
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
        let pattern = input(&keyword.pattern, "Pack {N} (the name alone if left empty)", window, cx);
        let name = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder("Pack");
            state.set_value(keyword.name.clone(), window, cx);
            state
        });
        subscriptions.push(cx.subscribe_in(&name, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } | InputEvent::Blur => this.commit_name(window, cx),
            _ => {}
        }));
        let mut area = |value: &str, placeholder: &str, window: &mut Window, cx: &mut Context<Self>| {
            let (value, placeholder) = (value.to_string(), placeholder.to_string());
            let state = cx.new(|cx| {
                let mut state = TextareaState::new(window, cx).placeholder(placeholder).auto_grow(1, 8);
                state.set_value(value, window, cx);
                state
            });
            subscriptions.push(cx.subscribe(&state, |this, _, event: &InputEvent, cx| this.field_event(event, cx)));
            state
        };
        let reminder = area(
            &keyword.reminder,
            "When you cast this creature, search your library for {N:a} card{N:s} named CARDNAME.",
            window,
            cx,
        );
        let example =
            area(&keyword.example, "Rules text for the example card (left empty: the keyword alone)", window, cx);
        self.fields = Some(Fields {
            id: entry.id.clone(),
            name,
            pattern,
            reminder,
            example,
            auto_reminder: keyword.auto_reminder,
            _subscriptions: subscriptions,
        });
    }

    fn field_event(&mut self, event: &InputEvent, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => self.schedule_save(cx),
            InputEvent::Blur => self.write_now(cx),
            _ => {}
        }
    }

    pub(super) fn set_auto_reminder(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(fields) = &mut self.fields {
            fields.auto_reminder = on;
            self.write_now(cx);
        }
    }

    fn schedule_save(&mut self, cx: &mut Context<Self>) {
        self.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AUTOSAVE_DELAY).await;
            this.update(cx, |this, cx| this.write_now(cx)).ok();
        }));
    }

    /// Writes the fields into the keyword's file if they changed it: the
    /// page shows the result at once; the file goes through the workspace
    /// (into its tab, if open) or, in a file's Preview, into the tab.
    pub(super) fn write_now(&mut self, cx: &mut Context<Self>) {
        self.save_task = None;
        let Some(fields) = &self.fields else { return };
        let Some(ix) = self.entries.iter().position(|entry| entry.id == fields.id) else { return };
        let keyword = fields.keyword(&self.entries[ix].keyword, cx);
        if keyword.name.is_empty() {
            self.message = Some("A keyword needs a name; the file keeps its old one until it has one.".into());
            cx.notify();
            return;
        }
        let text = keyword_files::with_fields(&self.text, &keyword);
        if text == self.text {
            return;
        }
        self.message = None;
        self.text = text.clone();
        self.entries[ix].keyword = keyword;
        cx.emit(KeywordsEvent::Write(self.entries[ix].path.clone(), text));
        cx.notify();
    }
}

impl KeywordsView {
    /// The name field's new name, if it changed: the keyword renamed, its
    /// pattern's words following, and the set's cards that use it with
    /// it ([`card::keywords::rename`]), as one history step.
    pub(super) fn commit_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.write_now(cx);
        let Some(fields) = &self.fields else { return };
        let Some(ix) = self.entries.iter().position(|entry| entry.id == fields.id) else { return };
        let new_name = fields.name.read(cx).value().trim().to_string();
        let old = self.entries[ix].keyword.clone();
        if new_name == old.name.trim() {
            return;
        }
        if new_name.is_empty() {
            self.message = Some("A keyword needs a name; it keeps its old one.".into());
            fields.name.update(cx, |state, cx| state.set_value(old.name.clone(), window, cx));
            cx.notify();
            return;
        }
        let new = card::keywords::rename::renamed(&old, &new_name);
        let text = keyword_files::with_fields(&self.text, &new);
        let cards = self.rename_cards(&old, &new);
        self.message = Some(rename_summary(&old.name, &new.name, cards).into());
        self.text = text.clone();
        self.entries[ix].keyword = new.clone();
        // The set's cards draw with the new keyword at once.
        for keyword in &mut self.set.keywords {
            if keyword.name.trim().eq_ignore_ascii_case(old.name.trim()) {
                *keyword = new.clone();
            }
        }
        // The pattern field follows (else the next save would undo it).
        if let Some(fields) = &mut self.fields {
            fields.show(&new, window, cx);
        }
        cx.emit(KeywordsEvent::Rename {
            path: self.entries[ix].path.clone(),
            text,
            old: Box::new(old),
            new: Box::new(new),
        });
        cx.notify();
    }
}

#[cfg(test)]
impl KeywordsView {
    /// Types `name` into the name field and presses Enter.
    pub fn rename_to(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(fields) = &self.fields {
            fields.name.update(cx, |state, cx| state.set_value(name.to_string(), window, cx));
        }
        self.commit_name(window, cx);
    }

    /// What the page says above its own fields (a rename's summary).
    pub fn message(&self) -> Option<String> {
        self.message.as_ref().map(|message| message.to_string())
    }
}

/// "Renamed Pack to Herd on 24 cards".
pub fn rename_summary(old: &str, new: &str, cards: usize) -> String {
    match cards {
        0 => format!("Renamed {} to {}; no card uses it yet", old.trim(), new.trim()),
        1 => format!("Renamed {} to {} on 1 card", old.trim(), new.trim()),
        n => format!("Renamed {} to {} on {n} cards", old.trim(), new.trim()),
    }
}
