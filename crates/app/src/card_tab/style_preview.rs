//! An art style file's Preview: the view of that one
//! style ([`ArtStylesView::for_file`]), following the editor's text as it
//! parses; while it doesn't, the error shows above the last style that
//! did. Its buttons go to the workspace as [`CardCommand::ArtStyle`], and
//! it shows the workspace's art batch as the set page does. Under the
//! style's parts, "Cards in this style (n)": the cards drawn in it by
//! default ([`style_cards`]), read in the background when the tab opens,
//! when cards change and when the set's `art_style` does.

use std::path::Path;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::lore::{LoreState, read_cards};
use super::{CardCommand, CardTab, describe_error};
use crate::art_styles_view::{ArtStylesEvent, ArtStylesView};
use crate::card_list::ListedCard;
use crate::theme;

/// The cards of the set at `root` whose art is drawn in style `id` by
/// default, with `set_style` (`set.toml`'s `art_style`) as the set's
/// default ([`card::art_styles::cards_in_style`]): name in `names`, mana
/// cost, and a note naming the faces when only some are drawn in it and
/// "set default" when they get it from `set.toml`.
pub(super) fn style_cards(root: &Path, id: &str, set_style: &str, names: &card::lang::Locale) -> Vec<ListedCard> {
    let styles = card::art_styles::list(root);
    let cards = read_cards(root);
    let mut listed: Vec<ListedCard> = card::art_styles::cards_in_style(&styles, set_style, id, &cards)
        .into_iter()
        .map(|found| {
            let mut notes: Vec<String> = found.faces.iter().map(|&ix| names.face_name(found.card, ix)).collect();
            if found.by_set {
                notes.push("set default".into());
            }
            ListedCard {
                name: names.full_name(found.card),
                path: found.path.to_path_buf(),
                mana_cost: found.card.mana_cost.clone(),
                note: (!notes.is_empty()).then(|| notes.join(" · ")),
            }
        })
        .collect();
    listed.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.path.cmp(&b.path)));
    listed
}

impl CardTab {
    /// Reads the style's cards again, in the background (the last asked
    /// for taking the place of one still reading).
    pub(super) fn refresh_style_cards(&mut self, cx: &mut Context<Self>) {
        let id = card::art_styles::id_of(&self.path);
        let (root, set_style, names) = {
            let project = self.project.read(cx);
            (project.root.clone(), project.set.art_style.clone(), crate::card_names::locale(&project.set).clone())
        };
        let read = cx.background_spawn(async move {
            let cards = style_cards(&root, &id, &set_style, &names);
            (cards, set_style)
        });
        self.lore_task = Some(cx.spawn(async move |this, cx| {
            let in_style = read.await;
            this.update(cx, |this, cx| {
                this.lore_task = None;
                this.take_lore(LoreState { in_style: Some(in_style), ..Default::default() }, cx);
            })
            .ok();
        }));
    }

    /// The style's cards as last read: name and note.
    #[cfg(test)]
    pub fn cards_in_style(&self) -> Vec<(String, Option<String>)> {
        let cards = self.lore.in_style.as_ref().map(|(cards, _)| cards.as_slice()).unwrap_or_default();
        cards.iter().map(|card| (card.name.clone(), card.note.clone())).collect()
    }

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
        let text = self.shown_text(cx);
        let start = format!("{key} = \"");
        let Some((line, value)) = text.lines().enumerate().find(|(_, line)| line.starts_with(&start)) else {
            return;
        };
        let column = value.trim_end().strip_suffix('"').unwrap_or(value).encode_utf16().count();
        let position = gpui_kit::component::input::Position::new(line as u32, column as u32);
        self.editor.update(cx, |editor, cx| editor.set_cursor_position(position, window, cx));
    }

    /// Puts the TOML's cursor at the start of `line`, from 1.
    pub fn cursor_at_line(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        let position = gpui_kit::component::input::Position::new(line.saturating_sub(1) as u32, 0);
        self.editor.update(cx, |editor, cx| editor.set_cursor_position(position, window, cx));
    }

    /// The TOML's cursor's line, from 1.
    #[cfg(test)]
    pub fn cursor_line(&self, cx: &App) -> usize {
        self.editor.read(cx).cursor_position().line as usize + 1
    }

    /// Whether the art backend is shown a style's reference images.
    pub fn set_takes_references(&mut self, takes: bool, cx: &mut Context<Self>) {
        self.takes_references = takes;
        if let Some(view) = &self.style_view {
            view.update(cx, |view, _| view.set_takes_references(takes));
        }
        cx.notify();
    }

    /// What [`Self::set_takes_references`] last said.
    #[cfg(test)]
    pub fn takes_references(&self) -> bool {
        self.takes_references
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
        let set_style = self.project.read(cx).set.art_style.clone();
        if let Some(entry) = &self.style_entry {
            view.update(cx, |view, cx| view.set_entry(entry, &set_style, cx));
        }
        // The set's default changed since the cards were read.
        let read_for = self.lore.in_style.as_ref().map(|(_, read_for)| read_for);
        if read_for.is_some_and(|read_for| *read_for != set_style) && self.lore_task.is_none() {
            self.refresh_style_cards(cx);
        }
        let cards = self.lore.in_style.as_ref().map(|(cards, _)| cards.clone());
        view.update(cx, |view, cx| view.set_cards(cards, cx));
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
