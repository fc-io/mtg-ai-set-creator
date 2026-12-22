//! The AI Prompts tab (Help ▸ AI Prompts): every prompt in
//! [`super::all`], read-only. Each section says what the prompt is for,
//! which backend gets it and what is added at request time, shows its
//! fixed text (selectable, with Copy) and, on request, the whole prompt
//! assembled for the open set and card, without sending anything.

use crate::zoom::pt;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui_kit::base::text::TextView;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{PromptDoc, Sample};
use crate::theme;

/// The tab's path: no file, a name of its own in `.mtg/`.
pub const TAB_FILE: &str = ".mtg/ai-prompts";

const INTRO: &str = "Everything the app sends to an AI: the agent (Codex or Claude) and the art backends. The fixed \
     text is what the app sends word for word; the rest is added for each request. Examples are assembled here from \
     the open set and card; nothing is sent.";

pub struct AiPromptsView {
    root: PathBuf,
    path: PathBuf,
    /// The card the examples are for: the card tab active before this one.
    card: Option<PathBuf>,
    docs: Vec<PromptDoc>,
    /// Each doc's fixed text, made once: it is the same for every set.
    fixed: Vec<SharedString>,
    /// The examples shown, by prompt id.
    examples: HashMap<&'static str, SharedString>,
    /// The section whose text was just copied.
    copied: Option<(&'static str, bool)>,
    /// The list's scroll, for the contents' links.
    scroll: ScrollHandle,
}

impl AiPromptsView {
    pub fn new(root: &Path, card: Option<PathBuf>) -> Self {
        let docs = super::all();
        let fixed = docs.iter().map(|doc| (doc.fixed)().into()).collect();
        Self {
            root: root.to_path_buf(),
            path: root.join(TAB_FILE),
            card,
            docs,
            fixed,
            examples: HashMap::new(),
            copied: None,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The card the examples are for; shown examples are made again.
    pub fn set_card(&mut self, card: Option<PathBuf>, cx: &mut Context<Self>) {
        if card.is_some() && card != self.card {
            self.card = card;
            let shown: Vec<&'static str> = self.examples.keys().copied().collect();
            let sample = self.sample();
            for id in shown {
                self.examples.insert(id, self.example(id, &sample));
            }
            cx.notify();
        }
    }

    fn sample(&self) -> Sample {
        Sample::load(&self.root, self.card.as_deref())
    }

    fn example(&self, id: &str, sample: &Sample) -> SharedString {
        self.docs.iter().find(|doc| doc.id == id).map(|doc| (doc.example)(sample)).unwrap_or_default().into()
    }

    /// Shows or hides `id`'s example.
    pub fn toggle_example(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if self.examples.remove(id).is_none() {
            let example = self.example(id, &self.sample());
            self.examples.insert(id, example);
        }
        cx.notify();
    }

    fn copy(&mut self, id: &'static str, example: bool, cx: &mut Context<Self>) {
        let Some(doc) = self.docs.iter().find(|doc| doc.id == id) else { return };
        let text =
            super::copy_text(doc, example.then(|| self.examples.get(id).map(|s| s.to_string())).flatten().as_deref());
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = Some((id, example));
        cx.notify();
    }
}

fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id(id.into())
        .flex_none()
        .px_2()
        .py(pt(2.))
        .rounded(pt(4.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.element_background)
        .text_size(theme::TEXT_UI_SM_SIZE)
        .hover(|el| el.bg(colors.ghost_element_hover))
        .cursor_pointer()
        .child(label.into())
}

/// `text` in a monospace block, selectable: a Markdown code block fenced
/// with more backticks than the text has in a row.
fn text_block(id: impl Into<ElementId>, text: &str, cx: &App) -> Div {
    let colors = theme::colors(cx);
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    div()
        .w_full()
        .p_2()
        .rounded(pt(4.))
        .border_1()
        .border_color(colors.border_variant)
        .bg(colors.element_background)
        .text_size(theme::TEXT_UI_SM_SIZE)
        .font_family(theme::BUFFER_FONT_FAMILY)
        .child(TextView::markdown(id, format!("{fence}text\n{text}\n{fence}\n")).selectable(true))
}

fn label_line(label: &'static str, text: impl Into<SharedString>, cx: &App) -> Div {
    let colors = theme::colors(cx);
    div()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text_muted)
        .child(div().text_color(colors.text_placeholder).child(label))
        .child(text.into())
}

impl AiPromptsView {
    fn section(&self, ix: usize, sample: Option<&Sample>, cx: &mut Context<Self>) -> AnyElement {
        let doc = &self.docs[ix];
        let colors = theme::colors(cx);
        let id = doc.id;
        let example = self.examples.get(id).cloned();
        let copied = |example: bool| self.copied == Some((id, example));
        div()
            .id(SharedString::from(format!("prompt-{id}")))
            .flex()
            .flex_col()
            .gap_1p5()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(colors.border_variant)
            .child(
                div()
                    .text_size(theme::TEXT_UI_SIZE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text)
                    .child(doc.title),
            )
            .child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(doc.purpose))
            .child(label_line("Sent to", doc.backend, cx))
            .child(label_line("Added at request time", doc.dynamic, cx))
            .children(doc.current.zip(sample).map(|(current, sample)| {
                div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.border_focused).child(current(sample))
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .pt_1()
                    .child(
                        div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child("FIXED TEXT"),
                    )
                    .child(div().flex_1())
                    .child(
                        button(
                            SharedString::from(format!("copy-{id}")),
                            if copied(false) { "Copied" } else { "Copy" },
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.copy(id, false, cx))),
                    )
                    .child(
                        button(
                            SharedString::from(format!("example-{id}")),
                            if example.is_some() {
                                "▾ Hide example"
                            } else {
                                "▸ Show example for the open card/set"
                            },
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_example(id, cx))),
                    ),
            )
            .child(text_block(SharedString::from(format!("fixed-{id}")), &self.fixed[ix], cx))
            .when_some(example, |el, example| {
                el.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .pt_1()
                        .child(
                            div()
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_placeholder)
                                .child("EXAMPLE, ASSEMBLED HERE AND NOT SENT"),
                        )
                        .child(div().flex_1())
                        .child(
                            button(
                                SharedString::from(format!("copy-example-{id}")),
                                if copied(true) { "Copied" } else { "Copy example" },
                                cx,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| this.copy(id, true, cx))),
                        ),
                )
                .child(text_block(SharedString::from(format!("example-text-{id}")), &example, cx))
            })
            .into_any_element()
    }
}

impl Render for AiPromptsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        // The set's art_style, for the sections that show it.
        let sample = self.docs.iter().any(|doc| doc.current.is_some()).then(|| {
            let set = card::project::load_set(&self.root).unwrap_or_default();
            Sample::of(&self.root, set, Vec::new(), None)
        });
        let contents: Vec<AnyElement> = self
            .docs
            .iter()
            .enumerate()
            .map(|(ix, doc)| {
                div()
                    .id(SharedString::from(format!("contents-{}", doc.id)))
                    .text_color(colors.border_focused)
                    .cursor_pointer()
                    .hover(|el| el.underline())
                    .child(doc.title)
                    // The intro and the contents come first.
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.scroll.scroll_to_top_of_item(ix + 1);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let sections: Vec<AnyElement> = (0..self.docs.len()).map(|ix| self.section(ix, sample.as_ref(), cx)).collect();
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
                    .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text).child("AI Prompts"))
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_muted)
                            .child(format!("{} prompts · read-only", self.docs.len())),
                    ),
            )
            .child(
                div()
                    .id("ai-prompts-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .px_4()
                            .pt_3()
                            .pb_1()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_muted)
                            .child(INTRO)
                            .child(div().flex().flex_row().flex_wrap().gap_x_3().gap_y_1().children(contents)),
                    )
                    .children(sections),
            )
    }
}
