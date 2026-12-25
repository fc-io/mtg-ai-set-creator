//! A keyword file's Preview: the Keywords page's view of that one keyword
//! ([`KeywordsView::for_file`]), following the editor's text as it
//! parses; while it doesn't, the error shows above the last version that
//! did. Its field edits go into the tab's text, which saves itself; a
//! card clicked opens through the workspace ([`CardCommand::Open`]).

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{CardCommand, CardTab, describe_error};
use crate::keywords_view::{KeywordsEvent, KeywordsView};
use crate::theme;

impl CardTab {
    pub(super) fn parse_keyword(&mut self, text: &str) {
        match card::keywords::files::entry_from_text(&self.path, text) {
            Ok(entry) => {
                self.keyword_entry = Some(entry);
                self.parse_error = None;
            }
            Err(err) => self.parse_error = Some(describe_error(text, &err)),
        }
    }

    /// The Preview's view, made the first time it shows.
    fn keyword_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<KeywordsView>> {
        if self.keyword_view.is_none() {
            let entry = self.keyword_entry.clone()?;
            let root = self.project.read(cx).root.clone();
            let text = self.shown_text(cx);
            let view = cx.new(|_| KeywordsView::for_file(&root, entry, text));
            view.update(cx, |view, cx| view.make_fields(window, cx));
            self._subscriptions.push(cx.subscribe_in(&view, window, |this, _, event: &KeywordsEvent, window, cx| {
                match event {
                    KeywordsEvent::Open(path) => cx.emit(CardCommand::Open(path.clone())),
                    KeywordsEvent::Write(_, text) => this.set_text(text, window, cx),
                    // The workspace writes the file and the cards, as one
                    // history step.
                    // Never from a file the tab couldn't read: the names
                    // are no names of the file.
                    KeywordsEvent::Rename { .. } if this.unreadable.is_some() => {}
                    rename @ KeywordsEvent::Rename { .. } => cx.emit(CardCommand::Keyword(rename.clone())),
                }
            }));
            self.keyword_view = Some(view);
        }
        self.keyword_view.clone()
    }

    /// The Preview's view, once it has shown.
    #[cfg(test)]
    pub fn keyword_view_for_test(&self) -> Option<Entity<KeywordsView>> {
        self.keyword_view.clone()
    }

    /// The keyword as the file's text last parsed.
    #[cfg(test)]
    pub fn keyword(&self) -> Option<&card::keywords::files::KeywordEntry> {
        self.keyword_entry.as_ref()
    }

    pub(super) fn render_keyword_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let Some(view) = self.keyword_view(window, cx) else {
            return div()
                .size_full()
                .p_8()
                .bg(colors.editor_background)
                .text_color(colors.text_muted)
                .child(format!(
                    "This keyword's TOML doesn't parse yet ({}); switch to TOML ({}) to fix it.",
                    self.parse_error.clone().unwrap_or_default(),
                    crate::keys::label("secondary-e")
                ))
                .into_any_element();
        };
        if let Some(entry) = self.keyword_entry.clone() {
            let text = self.shown_text(cx);
            view.update(cx, |view, cx| view.set_entry(&entry, &text, window, cx));
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.editor_background)
            .when_some(self.parse_error.clone(), |el, error| {
                el.child(
                    div()
                        .px_4()
                        .py_1p5()
                        .border_b_1()
                        .border_color(colors.border_variant)
                        .bg(colors.error.opacity(0.15))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text)
                        .child(format!("The TOML doesn't parse ({error}); this is the last version that did.")),
                )
            })
            .child(div().flex_1().min_h_0().child(view))
            .into_any_element()
    }
}
