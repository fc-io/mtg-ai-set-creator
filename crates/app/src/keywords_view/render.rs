//! Draws the Keywords page: a header with New keyword, the keywords
//! listed on the left, and the selected one on the right: how it reads
//! and example cards, its fields beside its parameters and placeholders
//! explained, and at the end the set's cards that use it.

use crate::zoom::pt;
use card::SetMeta;
use card::keywords::files::KeywordEntry;
use card::keywords::{preview, with_reminders};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{KeywordsEvent, KeywordsView};
use crate::theme;

/// How wide the example cards and the thumbnails of the set's cards are.
const EXAMPLE_WIDTH: f32 = 210.;
const THUMB_WIDTH: f32 = 130.;

impl KeywordsView {
    fn button(&self, id: &'static str, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
        let colors = theme::colors(cx);
        div()
            .id(id)
            .px_2()
            .py_0p5()
            .rounded(px(4.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.element_background)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text)
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .child(label.into())
    }

    fn label(text: impl Into<SharedString>, cx: &App) -> Div {
        div().text_size(theme::TEXT_UI_SM_SIZE).text_color(theme::colors(cx).text_placeholder).child(text.into())
    }

    fn render_row(&self, entry: &KeywordEntry, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let selected = self.selected.as_deref() == Some(entry.id.as_str());
        let id = entry.id.clone();
        let keyword = &entry.keyword;
        let used = self.cards.iter().filter(|card| preview::uses(&card.card, keyword)).count();
        let detail = match (&entry.error, keyword.reminder.trim()) {
            (Some(error), _) => format!("Doesn't load: {error}"),
            (None, "") => "No reminder text".to_string(),
            (None, reminder) => format!("({reminder})"),
        };
        div()
            .id(SharedString::from(format!("keyword-{}", entry.id)))
            .flex()
            .flex_col()
            .px_2()
            .py_1()
            .rounded(px(4.))
            .when(selected, |el| el.bg(colors.ghost_element_selected))
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| this.select(&id, window, cx)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(colors.text)
                    .child(entry.label().to_string())
                    .when(keyword.written() != keyword.name.trim(), |el| {
                        el.child(
                            div()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_muted)
                                .child(keyword.written().to_string()),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .child(format!("{used} card{}", if used == 1 { "" } else { "s" })),
                    ),
            )
            .child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(if entry.error.is_some() { colors.error } else { colors.text_muted })
                    .line_clamp(2)
                    .child(detail),
            )
            .into_any_element()
    }

    fn render_fields(&self, cx: &mut Context<Self>) -> Option<Div> {
        let fields = self.fields.as_ref()?;
        let auto = fields.auto_reminder;
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .child(Self::label("Name (Enter renames it on the set's cards too)", cx))
                .child(Input::new(&fields.name).small())
                .child(Self::label("Written on cards: {N} a number, {mana} a mana cost, {cost} a cost, {text} words", cx))
                .child(Input::new(&fields.pattern).small())
                .child(Self::label(
                    "Reminder text: {N:words} two, {N:a} a/two, {N:s} plural s, {N:card|cards}, {cost:+pay }, {this:creature}, CARDNAME",
                    cx,
                ))
                .child(crate::textarea_keys::textarea(&fields.reminder))
                .child(
                    Switch::new("keyword-auto-reminder")
                        .checked(auto)
                        .label("Draw the reminder text after the keyword on the set's cards")
                        .on_click(cx.listener(|this, on: &bool, _, cx| this.set_auto_reminder(*on, cx))),
                )
                .child(Self::label("Example card's rules text", cx))
                .child(crate::textarea_keys::textarea(&fields.example)),
        )
    }

    fn render_note(note: preview::ParamNote, cx: &App) -> Div {
        let colors = theme::colors(cx);
        let forms: Vec<Div> = match note.uses.is_empty() {
            true => vec![div().text_color(colors.text_muted).child("not in the reminder text")],
            false => note
                .uses
                .iter()
                .map(|(form, meaning)| div().text_color(colors.text_muted).child(format!("{form}: {meaning}")))
                .collect(),
        };
        div()
            .flex()
            .flex_col()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).text_color(colors.text).child(note.placeholder))
                    .child(div().flex_1().min_w_0().text_color(colors.text).child(note.what)),
            )
            .children(forms)
    }

    /// The pattern's parameters, then the reminder's other placeholders
    /// (`{this:…}`, CARDNAME), each with examples.
    fn render_params(&self, entry: &KeywordEntry, cx: &App) -> Div {
        let colors = theme::colors(cx);
        let notes = preview::param_notes(&entry.keyword);
        let others = preview::other_notes(&entry.keyword);
        let mut block = div().flex().flex_col().gap_1().child(Self::label("Parameters", cx));
        if notes.is_empty() {
            block = block.child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_muted)
                    .child("None: the keyword is written by its name alone."),
            );
        }
        for note in notes {
            block = block.child(Self::render_note(note, cx));
        }
        if !others.is_empty() {
            block = block.child(div().pt_2().child(Self::label("Other placeholders in the reminder text", cx)));
        }
        for note in others {
            block = block.child(Self::render_note(note, cx));
        }
        block
    }

    fn render_examples(&self, entry: &KeywordEntry, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let keyword = &entry.keyword;
        let cards = preview::example_cards(keyword);
        let drawn = [preview::drawn(keyword)];
        let set = SetMeta { keywords: drawn.to_vec(), ..self.set.clone() };
        let mut reads = div().flex().flex_col().gap_0p5();
        for card in &cards {
            let text = with_reminders(card, &drawn).rules_text.clone().unwrap_or_default();
            // The land and the Aura `{this:…}` brings: their keyword line,
            // after what they are.
            let text = match preview::example_kind(card) {
                Some(kind) => format!("On {kind}: {}", text.rsplit('\n').next().unwrap_or_default()),
                None => text,
            };
            reads = reads.child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child(text));
        }
        if keyword.reminder.trim().is_empty() {
            reads = reads.child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_muted)
                    .child("No reminder text to draw."),
            );
        }
        let images: Vec<AnyElement> = cards
            .iter()
            .enumerate()
            .map(|(ix, card)| {
                let slot = format!("keyword-example-{}-{ix}", entry.id);
                crate::card_image::view(
                    card,
                    &set,
                    &self.root,
                    crate::zoom::scaled(px(EXAMPLE_WIDTH), cx),
                    slot,
                    window,
                    cx,
                )
            })
            .collect();
        let note = (!keyword.auto_reminder && !keyword.reminder.trim().is_empty()).then(|| {
            div()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text_accent)
                .child("Drawn here with the reminder text; the set's cards don't get it (it's switched off above).")
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(Self::label("How it reads", cx))
            .child(reads)
            .children(note)
            .child(div().flex().flex_row().flex_wrap().gap_3().children(images))
    }

    /// The heading of the cards using `entry`'s keyword ("Used on 24
    /// cards"), and the line under it when none does.
    pub fn used_heading(&self, entry: &KeywordEntry) -> (String, String) {
        let n = self.cards_using(&entry.keyword).len();
        (format!("Used on {n} card{}", if n == 1 { "" } else { "s" }), format!("No cards use {} yet.", entry.label()))
    }

    /// The set's cards that use the keyword, at the end of the page.
    fn render_used(&self, entry: &KeywordEntry, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let cards = self.cards_using(&entry.keyword);
        let (title, empty) = self.used_heading(entry);
        // Named as the app lists cards (`crate::card_names`).
        let names: Vec<String> = {
            let listed = crate::card_names::locale(&self.set);
            cards.iter().map(|card| listed.name(&card.card).to_string()).collect()
        };
        let thumbs: Vec<AnyElement> = cards
            .iter()
            .zip(names)
            .enumerate()
            .map(|(ix, (card, name))| {
                let slot = format!("keyword-used-{}", card.id);
                let path = card.path.clone();
                div()
                    .id(("keyword-used", ix))
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(KeywordsEvent::Open(path.clone()))))
                    .child(crate::card_image::view(
                        &card.card,
                        &self.set,
                        &self.root,
                        crate::zoom::scaled(px(THUMB_WIDTH), cx),
                        slot,
                        window,
                        cx,
                    ))
                    .child(
                        div()
                            .w(pt(THUMB_WIDTH))
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_muted)
                            .truncate()
                            .child(name),
                    )
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(Self::label(title, cx))
            .when(thumbs.is_empty(), |el| {
                el.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(empty))
            })
            .child(div().flex().flex_row().flex_wrap().gap_3().children(thumbs))
    }

    fn render_detail(&self, entry: &KeywordEntry, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let open = entry.path.clone();
        let rel = card::paths::rel(&self.root, &entry.path);
        let body = match &entry.error {
            Some(error) => div()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.error)
                .child(format!("The file doesn't load ({error}); open its TOML to fix it.")),
            // The preview first, then the fields beside the parameters
            // (under them in a narrow pane).
            None => div()
                .flex()
                .flex_col()
                .gap_5()
                .child(self.render_examples(entry, window, cx))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap_6()
                        .child(div().w(pt(420.)).flex_none().children(self.render_fields(cx)))
                        .child(div().flex_1().min_w(pt(220.)).child(self.render_params(entry, cx))),
                )
                .child(self.render_used(entry, window, cx)),
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().text_size(rems(1.25)).text_color(colors.text).child(entry.label().to_string()))
                            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(rel)),
                    )
                    .child(div().flex_1())
                    .when(!self.single, |el| {
                        el.child(
                            self.button("keyword-edit-toml", "Open file", cx)
                                .on_click(cx.listener(move |_, _, _, cx| cx.emit(KeywordsEvent::Open(open.clone())))),
                        )
                    }),
            )
            .when_some(self.message.clone(), |el, message| {
                el.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_accent).child(message))
            })
            .child(body)
            .into_any_element()
    }
}

impl Render for KeywordsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let detail = self.selected_entry().cloned().map(|entry| self.render_detail(&entry, window, cx));
        if self.single {
            return div()
                .id("keyword-detail")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .bg(colors.editor_background)
                .children(detail)
                .into_any_element();
        }
        let rows: Vec<AnyElement> = self.entries.clone().iter().map(|entry| self.render_row(entry, cx)).collect();
        let empty = rows.is_empty().then(|| {
            div()
                .p_2()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text_placeholder)
                .child("No keywords yet. New keyword makes keywords/<name>.toml; MSE imports bring theirs.")
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.editor_background)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .h(pt(32.))
                    .px_3()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child("Keywords"))
                    .child(
                        div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(format!(
                            "{} in keywords/ · reminder text drawn on cards by itself",
                            self.entries.len()
                        )),
                    )
                    .child(div().flex_1())
                    .child(
                        self.button("keyword-new", "New keyword", cx)
                            .on_click(cx.listener(|this, _, window, cx| this.new_keyword(window, cx))),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .child(
                        div()
                            .id("keywords-list")
                            .w(pt(300.))
                            .flex_none()
                            .h_full()
                            .overflow_y_scroll()
                            .p_1()
                            .border_r_1()
                            .border_color(colors.border_variant)
                            .children(rows)
                            .children(empty),
                    )
                    .child(
                        div()
                            .id("keyword-detail")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .children(detail),
                    ),
            )
            .into_any_element()
    }
}
