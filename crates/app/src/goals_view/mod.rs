//! `goals.toml`'s Preview: the set's goal settings ([`page`]), what the
//! goals are based on, the size, the rarities, colours, card types, mana
//! curve, creatures at common and each colour's common curve, every goal
//! a number field. It follows the tab's text as it parses (while it
//! doesn't, the error shows over the last goals that did), and each change
//! is the tab's text with a [`GoalEdit`] applied
//! ([`card::targets_edit::apply_goals`], only the lines it names), which
//! the tab takes ([`GoalsEvent::Write`]) and saves by itself. The set page
//! (`set.toml`) counts the cards against these goals.

mod labels;
mod page;

use card::targets::{Resolved, Targets};
use card::targets_edit::GoalEdit;
use gpui_kit::*;

pub enum GoalsEvent {
    /// The file's text with a goal changed.
    Write(String),
}

pub struct GoalsView {
    /// The set's name, for the heading.
    name: String,
    /// The file's text as last given.
    text: String,
    /// Its goals as they last parsed, and resolved.
    targets: Targets,
    resolved: Resolved,
    /// Why the text doesn't parse now, if it doesn't.
    error: Option<String>,
    inputs: page::GoalInputs,
}

impl EventEmitter<GoalsEvent> for GoalsView {}

impl GoalsView {
    pub fn new(name: String, text: &str) -> Self {
        let mut view = Self {
            name,
            text: String::new(),
            targets: Targets::default(),
            resolved: Targets::default().resolve(),
            error: None,
            inputs: Default::default(),
        };
        view.set_text(text);
        view
    }

    /// Takes the tab's text: its goals when it parses, else the error.
    pub fn set_text(&mut self, text: &str) {
        if text == self.text && (self.error.is_some() || !text.is_empty()) {
            return;
        }
        self.text = text.to_string();
        match card::goals::from_toml(text) {
            Ok(targets) => {
                self.resolved = targets.resolve();
                self.targets = targets;
                self.error = None;
            }
            Err(err) => self.error = Some(err.message().to_string()),
        }
    }

    /// Why the text doesn't parse, if it doesn't.
    #[cfg(test)]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    #[cfg(test)]
    pub fn resolved(&self) -> &Resolved {
        &self.resolved
    }

    /// The text with `edit` applied, for the tab to take.
    pub(crate) fn edit_goal(&mut self, edit: GoalEdit, cx: &mut Context<Self>) {
        if self.error.is_some() {
            return;
        }
        match card::targets_edit::apply_goals(&self.text, &edit, &self.resolved) {
            Ok(text) => {
                self.set_text(&text);
                cx.emit(GoalsEvent::Write(text));
                cx.notify();
            }
            Err(err) => {
                self.error = Some(err);
                cx.notify();
            }
        }
    }
}

impl Render for GoalsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_goal_inputs(window, cx);
        self.render_page(cx)
    }
}

#[cfg(test)]
mod tests;
