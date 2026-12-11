//! An art style file's Preview: the Art Styles page's view of that one
//! style ([`ArtStylesView::for_file`]), following the editor's text as it
//! parses; while it doesn't, the error shows above the last style that
//! did. Its buttons go to the workspace as [`CardCommand::ArtStyle`], and
//! it shows the workspace's art batch as the Art Styles page does.

use std::path::PathBuf;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{CardCommand, CardTab, describe_error};
use crate::art_styles_view::{ArtStylesEvent, ArtStylesView};
use crate::theme;

impl CardTab {
    pub(super) fn parse_style(&mut self, text: &str) {
        match card::art_styles::entry_from_text(&self.path, text) {
            Ok(entry) => {
                self.style_entry = Some(entry);
                self.parse_error = None;
            }
            Err(err) => self.parse_error = Some(describe_error(text, &err)),
        }
    }

    /// The Preview's view, made the first time it shows.
    fn style_view(&mut self, cx: &mut Context<Self>) -> Option<Entity<ArtStylesView>> {
        if self.style_view.is_none() {
            let entry = self.style_entry.clone()?;
            let (root, set_style) = {
                let project = self.project.read(cx);
                (project.root.clone(), project.set.art_style.clone())
            };
            let view = cx.new(|_| ArtStylesView::for_file(&root, entry, set_style));
            view.update(cx, |view, cx| {
                view.set_card(self.style_card.clone(), cx);
                view.set_takes_references(self.takes_references);
                if let Some(workspace) = self.workspace.as_ref().and_then(WeakEntity::upgrade) {
                    view.watch(&workspace, cx);
                }
            });
            self._subscriptions.push(
                cx.subscribe(&view, |_, _, event: &ArtStylesEvent, cx| cx.emit(CardCommand::ArtStyle(event.clone()))),
            );
            self.style_view = Some(view);
        }
        self.style_view.clone()
    }

    /// The card "Draw a test image of …" is for: the card tab active
    /// before this one. `None` keeps the one it has.
    pub fn set_style_card(&mut self, card: Option<PathBuf>, cx: &mut Context<Self>) {
        if card.is_none() || card == self.style_card {
            return;
        }
        self.style_card = card;
        if let Some(view) = &self.style_view {
            view.update(cx, |view, cx| view.set_card(self.style_card.clone(), cx));
        }
        cx.notify();
    }

    /// The workspace whose art batch the Preview shows.
    pub fn set_workspace(&mut self, workspace: WeakEntity<crate::workspace::Workspace>) {
        self.workspace = Some(workspace);
    }

    /// The style as the file's text last parsed.
    #[cfg(test)]
    pub fn style(&self) -> Option<&card::art_styles::StyleEntry> {
        self.style_entry.as_ref()
    }

    /// Puts the TOML's cursor in `key = "…"`'s value (a new style's
    /// `prompt`, a copy's `name`), at its end.
    pub fn cursor_in_value(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text(cx);
        let start = format!("{key} = \"");
        let Some((line, value)) = text.lines().enumerate().find(|(_, line)| line.starts_with(&start)) else {
            return;
        };
        let column = value.trim_end().strip_suffix('"').unwrap_or(value).encode_utf16().count();
        let position = gpui_kit::component::input::Position::new(line as u32, column as u32);
        self.editor.update(cx, |editor, cx| editor.set_cursor_position(position, window, cx));
    }

    pub fn style_card(&self) -> Option<PathBuf> {
        self.style_card.clone()
    }

    /// Whether the art backend is shown a style's reference images.
    pub fn set_takes_references(&mut self, takes: bool, cx: &mut Context<Self>) {
        self.takes_references = takes;
        if let Some(view) = &self.style_view {
            view.update(cx, |view, _| view.set_takes_references(takes));
        }
        cx.notify();
    }

    pub(super) fn render_style_preview(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let Some(view) = self.style_view(cx) else {
            return div()
                .size_full()
                .p_8()
                .bg(colors.editor_background)
                .text_color(colors.text_muted)
                .child(format!(
                    "This style's TOML doesn't parse yet ({}); switch to TOML ({}) to fix it.",
                    self.parse_error.clone().unwrap_or_default(),
                    crate::keys::label("secondary-e")
                ))
                .into_any_element();
        };
        if let Some(entry) = &self.style_entry {
            let set_style = self.project.read(cx).set.art_style.clone();
            view.update(cx, |view, cx| view.set_entry(entry, &set_style, cx));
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
