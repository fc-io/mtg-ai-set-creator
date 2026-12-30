//! Draws `set.toml`'s Preview: the set's name, code and description, its
//! default art style, the set symbol, the collector line and the
//! archetypes, one section each, with a note on the settings it leaves to
//! the TOML.

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{SetTomlEvent, SetTomlView};
use crate::zoom::pt;
use crate::{dropdown, theme};

/// The page's width at most, as the Keywords page's fields have it.
const MAX_WIDTH: f32 = 720.;

fn label(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_size(theme::TEXT_UI_SM_SIZE).text_color(theme::colors(cx).text_placeholder).child(text.into())
}

fn heading(text: &'static str, cx: &App) -> Div {
    let colors = theme::colors(cx);
    div()
        .pt_3()
        .pb_1()
        .border_b_1()
        .border_color(colors.border_variant)
        .text_size(theme::TEXT_UI_SIZE)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors.text)
        .child(text)
}

fn link(id: impl Into<ElementId>, text: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id(id)
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text_accent)
        .cursor_pointer()
        .hover(|el| el.underline())
        .child(text.into())
}

impl SetTomlView {
    pub(super) fn render_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let Some(inputs) = &self.inputs else { return div().into_any_element() };
        let title = match self.set.name.trim() {
            "" => "Untitled set".to_string(),
            name => name.to_string(),
        };
        let page = div()
            .w_full()
            .max_w(px(MAX_WIDTH))
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_baseline()
                    .gap_3()
                    .child(div().text_size(pt(22.)).font_weight(FontWeight::SEMIBOLD).text_color(colors.text).child(title))
                    .child(div().text_color(colors.text_muted).child("set.toml")),
            )
            .when_some(self.error.clone(), |el, error| {
                el.child(
                    div()
                        .px_3()
                        .py_1p5()
                        .rounded(px(4.))
                        .bg(colors.error.opacity(0.15))
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text)
                        .child(format!(
                            "The TOML doesn't parse ({error}); these are the settings as it last did, and edits wait until it does."
                        )),
                )
            })
            .child(heading("Set", cx))
            .child(label("Name", cx))
            .child(Input::new(&inputs.name).small())
            .child(label("Code: three to five letters, on the collector line", cx))
            .child(div().w(px(160.)).child(Input::new(&inputs.code).small()))
            .child(label("Description", cx))
            .child(crate::textarea_keys::textarea(&inputs.description))
            .child(heading("Art", cx))
            .child(label("Default art style, for generated art (a card's own style wins)", cx))
            .child(self.render_art_style(cx))
            .child(heading("Set symbol", cx))
            .child(self.render_symbol(cx))
            .child(heading("Language", cx))
            .child(label(
                "What the cards are drawn and shown in: their [lang.sv] text over the English, which stays the card (docs/languages.md)",
                cx,
            ))
            .child(self.render_language(cx))
            .child(heading("Collector line", cx))
            .child(label("Copyright: the legal line at the bottom right", cx))
            .child(Input::new(&inputs.copyright).small())
            .child(heading("Archetypes", cx))
            .child(label("Draft archetypes, one per color pair; cards say which they are for with archetype", cx))
            .children(self.render_archetypes(cx))
            .child(
                div().pt_1().child(
                    Button::new("set-add-archetype")
                        .label("+ Add archetype")
                        .outline()
                        .small()
                        .on_click(cx.listener(|this, _, _, cx| this.add_archetype(cx))),
                ),
            )
            .when_some(self.render_other(cx), |el, other| el.child(other));
        div()
            .id("set-toml-preview")
            .size_full()
            .overflow_y_scroll()
            .bg(colors.editor_background)
            .p_6()
            .child(page)
            .into_any_element()
    }

    /// The set's language: English, Svenska, and any other code the file
    /// names; the collector line prints its code (`EN`, `SV`).
    fn render_language(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = card::lang::code(&self.set.language);
        let mut choices: Vec<(String, String)> =
            card::lang::LANGUAGES.iter().map(|(code, name)| (code.to_string(), name.to_string())).collect();
        if !choices.iter().any(|(code, _)| *code == current) {
            choices.push((current.clone(), card::lang::display_name(&current)));
        }
        let label: SharedString = card::lang::display_name(&current).into();
        let this = cx.entity().downgrade();
        Button::new("set-language").label(label).outline().small().dropdown_caret(true).dropdown_menu(
            move |mut menu, _, _| {
                for (code, name) in &choices {
                    let this = this.clone();
                    let pick = code.clone();
                    menu = menu.item(dropdown::choice(name.clone(), *code == current).on_click(
                        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            this.update(cx, |this, cx| this.pick_language(&pick, cx)).ok();
                        },
                    ));
                }
                menu
            },
        )
    }

    fn render_art_style(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let choices = self.art_style_choices();
        let current = self.set.art_style.trim().to_string();
        let name = |id: &str| choices.styles.iter().find(|(style, _)| style == id).map(|(_, name)| name.clone());
        let label: SharedString = match current.as_str() {
            "" => "Built-in default".into(),
            id => name(id).unwrap_or_else(|| format!("Text: {id}").into()),
        };
        let this = cx.entity().downgrade();
        let styles = choices.styles.clone();
        Button::new("set-art-style").label(label).outline().small().dropdown_caret(true).dropdown_menu(
            move |menu, _, _| {
                let pick = |id: Option<String>| {
                    let this = this.clone();
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        this.update(cx, |this, cx| this.pick_art_style(id.clone(), cx)).ok();
                    }
                };
                let mut menu = menu
                    .item(dropdown::choice("Built-in default", current.is_empty()).on_click(pick(None)))
                    .item(PopupMenuItem::separator());
                for (id, name) in &styles {
                    menu =
                        menu.item(dropdown::choice(name.clone(), *id == current).on_click(pick(Some(id.to_string()))));
                }
                menu
            },
        )
    }

    fn render_symbol(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let used = card::set_symbol::resolved(&self.root, &self.set);
        let mut el = div().flex().flex_col().gap_1p5().child(
            link("set-symbol-overview", "Set symbol overview…", cx).on_click(cx.listener(|this, _, _, cx| {
                cx.emit(SetTomlEvent::Open(this.root.join(crate::symbol_view::TAB_FILE)));
            })),
        );
        match used {
            Some(rel) => {
                let path = self.root.join(&rel);
                let images = crate::symbol_preview::images(&self.root, &path, cx);
                el = el
                    .child(div().flex().flex_row().items_end().gap_4().children(images.into_iter().map(|image| {
                        let (w, h) = (image.size(0).width.0 as f32, image.size(0).height.0 as f32);
                        // Twice as large as on a card on screen.
                        img(image).w(px(w / 4.)).h(px(h / 4.))
                    })))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_3()
                            .child(
                                div()
                                    .text_size(theme::TEXT_UI_SM_SIZE)
                                    .text_color(colors.text_muted)
                                    .child(rel.clone()),
                            )
                            .child(
                                link("set-symbol-open", "Open to change it", cx).on_click(
                                    cx.listener(move |_, _, _, cx| cx.emit(SetTomlEvent::Open(path.clone()))),
                                ),
                            ),
                    );
            }
            None => {
                el = el.child(label(
                    "Cards show the default rarity gems. Generate or import a design in Set symbol overview.",
                    cx,
                ))
            }
        }
        let named = self.symbol().trim();
        if !named.is_empty() && !card::paths::is_inside(named) {
            let message = match card::paths::device_part(named) {
                Some(name) => format!(
                    "set.toml's symbol {named} is named {name}, a name Windows keeps for a device, so it isn't used: \
                     rename the file"
                ),
                None => format!(
                    "set.toml's symbol {named} is outside this set, so it isn't used: cards show the template's, \
                     and exports have none. Put the SVG in the set (template/set-symbol/symbol.svg) to use it."
                ),
            };
            el = el.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.error).child(message));
        }
        if self.has_symbol_line()
            && let Some(inputs) = &self.inputs
        {
            el = el
                .child(label("set.toml's own symbol file, which wins over the template's (empty: the template's)", cx))
                .child(Input::new(&inputs.symbol).small());
        }
        el
    }

    fn render_archetypes(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let colors = theme::colors(cx);
        let this = cx.entity().downgrade();
        self.archetypes
            .iter()
            .zip(&self.set.archetypes)
            .enumerate()
            .map(|(ix, (row, archetype))| {
                let this = this.clone();
                let current = archetype.pair.to_uppercase();
                let pair = Button::new(("set-archetype-pair", ix))
                    .label(if current.is_empty() { "Pair".to_string() } else { current.clone() })
                    .outline()
                    .small()
                    .dropdown_caret(true)
                    .dropdown_menu(move |mut menu, _, _| {
                        for pair in card::set_edit::PAIRS {
                            let this = this.clone();
                            menu = menu.item(
                                dropdown::choice(
                                    pair,
                                    card::targets::pair_colors(pair) == card::targets::pair_colors(&current),
                                )
                                .on_click(move |_, _, cx| {
                                    this.update(cx, |this, cx| this.set_pair(ix, pair, cx)).ok();
                                }),
                            );
                        }
                        menu
                    });
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .py_1p5()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(pair)
                            .child(div().flex_1().child(Input::new(&row.name).small()))
                            .child(
                                Button::new(("set-archetype-remove", ix))
                                    .label("Remove")
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(move |this, _, _, cx| this.remove_archetype(ix, cx))),
                            ),
                    )
                    .child(crate::textarea_keys::textarea(&row.description))
                    .into_any_element()
            })
            .collect()
    }

    /// "2 more settings in the TOML (targets, mystery)", linking to it.
    fn render_other(&self, cx: &mut Context<Self>) -> Option<Div> {
        let n = self.other.len();
        if n == 0 {
            return None;
        }
        let text = match n {
            1 => format!("1 more setting in the TOML ({})", self.other[0]),
            n => format!("{n} more settings in the TOML ({})", self.other.join(", ")),
        };
        Some(
            div().pt_4().flex().flex_row().gap_2().child(label(text, cx)).child(
                link("set-show-toml", format!("Show the TOML ({})", crate::keys::label("secondary-e")), cx)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SetTomlEvent::ShowToml))),
            ),
        )
    }
}
