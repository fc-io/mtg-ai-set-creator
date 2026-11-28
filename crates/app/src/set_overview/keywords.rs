//! The set page's Keywords panel: the set's own keywords (`[[keywords]]`
//! in `set.toml`, [`card::keywords`]), each with how it's written and its
//! reminder text. Clicking one edits it in place (name, how it's written,
//! reminder text, a note on how it works, whether cards get the reminder
//! drawn); + Add keyword makes one. Save and Delete go to the workspace,
//! which writes `set.toml` ([`OverviewEvent::Keyword`]).

use crate::zoom::pt;
use card::keywords::Keyword;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::header::stat_block;
use super::{OverviewEvent, SetOverview};
use crate::theme;

/// A keyword being edited.
pub(super) struct KeywordEditor {
    /// Its index in `[[keywords]]`; the count of them for a new one.
    index: usize,
    /// It as it was, its unknown fields (an import's `[keywords.mse]`) kept.
    original: Keyword,
    name: Entity<InputState>,
    pattern: Entity<InputState>,
    reminder: Entity<TextareaState>,
    rules: Entity<TextareaState>,
    auto_reminder: bool,
    /// Why it can't be saved.
    note: Option<String>,
}

/// What's wrong with a keyword named `name` among `others` (the set's
/// other keywords), if anything.
pub(super) fn name_problem(name: &str, others: &[&Keyword]) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return Some("A keyword needs a name.".into());
    }
    others
        .iter()
        .any(|other| other.name.trim().eq_ignore_ascii_case(name))
        .then(|| format!("The set has a keyword named {name} already."))
}

impl SetOverview {
    /// Edits keyword `index` (one past the last: a new one).
    fn edit_keyword(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let original = self
            .project
            .read(cx)
            .set
            .keywords
            .get(index)
            .cloned()
            .unwrap_or_else(|| Keyword { auto_reminder: true, ..Default::default() });
        let input = |value: &str, placeholder: &str, window: &mut Window, cx: &mut Context<Self>| {
            let (value, placeholder) = (value.to_string(), placeholder.to_string());
            cx.new(|cx| {
                let mut state = InputState::new(window, cx).placeholder(placeholder);
                state.set_value(value, window, cx);
                state
            })
        };
        let area = |value: &str, placeholder: &str, window: &mut Window, cx: &mut Context<Self>| {
            let (value, placeholder) = (value.to_string(), placeholder.to_string());
            cx.new(|cx| {
                let mut state = TextareaState::new(window, cx).placeholder(placeholder).auto_grow(1, 5);
                state.set_value(value, window, cx);
                state
            })
        };
        let name = input(&original.name, "Pack", window, cx);
        let pattern = input(&original.pattern, "Pack {N}", window, cx);
        let reminder = area(&original.reminder, "Search your library for {N} …", window, cx);
        let rules = area(&original.rules, "Pack N — a note for designers and the agent", window, cx);
        name.update(cx, |state, cx| state.focus(window, cx));
        self.keyword_editor = Some(KeywordEditor {
            index,
            auto_reminder: original.auto_reminder,
            original,
            name,
            pattern,
            reminder,
            rules,
            note: None,
        });
        cx.notify();
    }

    fn save_keyword(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.keyword_editor else { return };
        let name = editor.name.read(cx).value().trim().to_string();
        let keywords = &self.project.read(cx).set.keywords;
        let others: Vec<&Keyword> =
            keywords.iter().enumerate().filter(|(ix, _)| *ix != editor.index).map(|(_, k)| k).collect();
        if let Some(problem) = name_problem(&name, &others) {
            editor.note = Some(problem);
            cx.notify();
            return;
        }
        let keyword = Keyword {
            name,
            pattern: editor.pattern.read(cx).value().trim().to_string(),
            reminder: editor.reminder.read(cx).value().trim().to_string(),
            rules: editor.rules.read(cx).value().trim().to_string(),
            auto_reminder: editor.auto_reminder,
            extra: editor.original.extra.clone(),
        };
        let index = editor.index.min(keywords.len());
        self.keyword_editor = None;
        cx.emit(OverviewEvent::Keyword(index, Some(Box::new(keyword))));
        cx.notify();
    }

    fn delete_keyword(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.keyword_editor.take() else { return };
        if editor.index < self.project.read(cx).set.keywords.len() {
            cx.emit(OverviewEvent::Keyword(editor.index, None));
        }
        cx.notify();
    }

    pub(super) fn render_keywords(&self, colors: &theme::ThemeColors, cx: &mut Context<Self>) -> Div {
        let keywords = self.project.read(cx).set.keywords.clone();
        let editing = self.keyword_editor.as_ref().map(|editor| editor.index);
        let mut block = stat_block(format!("KEYWORDS · {}", keywords.len()), colors);
        if keywords.is_empty() && editing.is_none() {
            block = block.child(
                div()
                    .max_w(pt(300.))
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .child("The set's own keywords, with reminder text drawn on cards (docs/set-format.md)."),
            );
        }
        for (ix, keyword) in keywords.iter().enumerate() {
            if editing == Some(ix) {
                block = block.child(self.render_keyword_editor(colors, cx));
                continue;
            }
            block = block.child(
                div()
                    .id(("overview-keyword", ix))
                    .flex()
                    .flex_col()
                    .px_1()
                    .rounded(pt(3.))
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| this.edit_keyword(ix, window, cx)))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.text)
                                    .child(keyword.name.clone()),
                            )
                            .when(keyword.written() != keyword.name.trim(), |el| {
                                el.child(div().text_color(colors.text_muted).child(keyword.written().to_string()))
                            })
                            .when(!keyword.auto_reminder && !keyword.reminder.is_empty(), |el| {
                                el.child(div().text_color(colors.text_placeholder).child("· reminder not on cards"))
                            }),
                    )
                    .child(div().max_w(pt(420.)).text_color(colors.text_placeholder).child(
                        match (keyword.reminder.trim(), keyword.rules.trim()) {
                            ("", "") => "No reminder text".to_string(),
                            ("", rules) => rules.lines().next().unwrap_or("").to_string(),
                            (reminder, _) => format!("({reminder})"),
                        },
                    )),
            );
        }
        if editing.is_some_and(|ix| ix >= keywords.len()) {
            block = block.child(self.render_keyword_editor(colors, cx));
        }
        if editing.is_none() {
            let next = keywords.len();
            block = block.child(
                div()
                    .id("overview-keyword-add")
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.border_focused)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| this.edit_keyword(next, window, cx)))
                    .child("+ Add keyword"),
            );
        }
        block
    }

    fn render_keyword_editor(&self, colors: &theme::ThemeColors, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = &self.keyword_editor else { return div().into_any_element() };
        let existing = editor.index < self.project.read(cx).set.keywords.len();
        let auto = editor.auto_reminder;
        let label = |text: &'static str| div().text_color(colors.text_placeholder).child(text);
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .p_2()
            .rounded(pt(4.))
            .border_1()
            .border_color(colors.border_focused)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .child(label("Name"))
            .child(Input::new(&editor.name).small())
            .child(label("Written on cards ({N} a number, {mana}, {cost}, {text})"))
            .child(Input::new(&editor.pattern).small())
            .child(label("Reminder text"))
            .child(Textarea::new(&editor.reminder))
            .child(label("How it works (not on cards)"))
            .child(Textarea::new(&editor.rules))
            .child(
                Switch::new("overview-keyword-auto")
                    .checked(auto)
                    .label("Draw the reminder text after the keyword on cards")
                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                        if let Some(editor) = &mut this.keyword_editor {
                            editor.auto_reminder = *on;
                            cx.notify();
                        }
                    })),
            )
            .when_some(editor.note.clone(), |el, note| el.child(div().text_color(colors.error).child(note)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(
                        Button::new("overview-keyword-save")
                            .label("Save")
                            .primary()
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| this.save_keyword(cx))),
                    )
                    .child(Button::new("overview-keyword-cancel").label("Cancel").ghost().small().on_click(
                        cx.listener(|this, _, _, cx| {
                            this.keyword_editor = None;
                            cx.notify();
                        }),
                    ))
                    .when(existing, |el| {
                        el.child(
                            Button::new("overview-keyword-delete")
                                .label("Delete")
                                .ghost()
                                .small()
                                .on_click(cx.listener(|this, _, _, cx| this.delete_keyword(cx))),
                        )
                    }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::name_problem;
    use card::keywords::Keyword;

    #[test]
    fn a_keyword_needs_a_name_of_its_own() {
        let pack = Keyword { name: "Pack".into(), ..Default::default() };
        assert!(name_problem("  ", &[]).is_some());
        assert!(name_problem("pack", &[&pack]).unwrap().contains("already"));
        assert_eq!(name_problem("Herd", &[&pack]), None);
    }
}
