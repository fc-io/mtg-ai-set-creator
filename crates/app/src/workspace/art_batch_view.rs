//! Draws "Generate Art for Cards Without Art…" and "Draw All Art in a
//! Style…" ([`super::art_batch`]): the
//! confirmation over the window (a style batch's choice of the current
//! filter's cards or all of them while the filter hides some, the first
//! few cards, and "Use the new art right away"), the progress in the
//! status bar, and the batch's panel above the status bar.

use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Workspace;
use super::art_batch::PromptChoice;
use crate::art::batch::{self, Status};
use crate::theme;

impl Workspace {
    /// A style batch's "Style ▾": the style its images are drawn in.
    fn render_style_picker(&self, current: &str, cx: &mut Context<Self>) -> AnyElement {
        use gpui_kit::component::Sizable as _;
        use gpui_kit::component::button::Button;
        use gpui_kit::component::menu::DropdownMenu as _;
        let root = self.root(cx);
        let styles: Vec<(String, String)> = card::art_styles::list(&root)
            .into_iter()
            .map(|entry| (entry.id.clone(), entry.label().to_string()))
            .collect();
        let label = styles.iter().find(|(id, _)| id == current).map_or(current.to_string(), |(_, name)| name.clone());
        let current = current.to_string();
        let this = cx.entity().downgrade();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child("Style:")
            .child(Button::new("batch-style").label(label).outline().small().dropdown_caret(true).dropdown_menu(
                move |menu, _, _| {
                    styles.iter().fold(menu, |menu, (id, name)| {
                        let (this, id) = (this.clone(), id.clone());
                        menu.item(crate::dropdown::choice(name.clone(), id == current).on_click(move |_, _, cx| {
                            this.update(cx, |this, cx| {
                                if let Some(confirm) = &mut this.batch.confirm {
                                    confirm.style = Some(id.clone());
                                }
                                cx.notify();
                            })
                            .ok();
                        }))
                    })
                },
            ))
            .into_any_element()
    }

    pub(super) fn render_batch_confirm(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let confirm = self.batch.confirm.as_ref()?;
        let colors = theme::colors(cx);
        let button = |id: &'static str, label: String, primary: bool| {
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded(px(4.))
                .border_1()
                .border_color(if primary { colors.border_focused } else { colors.border })
                .bg(if primary { colors.ghost_element_selected } else { colors.element_background })
                .text_color(colors.text)
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .child(label)
        };
        let muted = |text: String| div().text_color(colors.text_muted).child(text);
        let count = confirm.missing.len();
        let images = confirm.images();
        let without_prompt = confirm.without_prompt();
        let estimate = batch::describe_estimate(self.art_backend.as_ref(), images, confirm.parallel);
        // What draws: the backend and the model that decides its pictures.
        let model_line = crate::art::model_line::for_backend(self.art_backend.as_ref());

        let names = confirm.listed();
        // The bar counts cards like the other views. A matching card can
        // have zero, one or several faces eligible for this job.
        let bar = crate::filter_bar::inset("batch-filter", &self.filters, self.filters.read(cx).counts(), cx);
        let style_picker = confirm.style.clone().map(|style| self.render_style_picker(&style, cx));
        let radio = |id: &'static str, on: bool, label: String| {
            div()
                .id(id)
                .flex()
                .flex_row()
                .gap_2()
                .px_2()
                .py_0p5()
                .rounded(px(4.))
                .when(on, |el| el.bg(colors.ghost_element_selected))
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .text_color(if on { colors.text } else { colors.text_muted })
                .child(if on { "◉" } else { "○" })
                .child(label)
        };
        let choice = |id: &'static str, choice: PromptChoice, label: String| {
            radio(id, confirm.prompts == choice, label).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(confirm) = &mut this.batch.confirm {
                    confirm.prompts = choice;
                }
                cx.notify();
            }))
        };
        // Right under the style: the filter's cards (the default) or all.
        let filter_choice = confirm.filter.as_ref().map(|filter| {
            div()
                .flex()
                .flex_col()
                .child(
                    radio("batch-cards-filtered", !filter.all_cards, filter.filtered_label())
                        .on_click(cx.listener(|this, _, _, cx| this.set_batch_all_cards(false, cx))),
                )
                .child(
                    radio("batch-cards-all", filter.all_cards, filter.all_label())
                        .on_click(cx.listener(|this, _, _, cx| this.set_batch_all_cards(true, cx))),
                )
        });
        let step = |id: &'static str, label: &'static str, delta: isize| {
            div()
                .id(id)
                .px_1p5()
                .rounded(px(4.))
                .border_1()
                .border_color(colors.border)
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(confirm) = &mut this.batch.confirm {
                        // 1 to 8; Codex at most 3.
                        let most = this.art_backend.max_parallel();
                        confirm.parallel = confirm.parallel.saturating_add_signed(delta).clamp(1, most);
                    }
                    cx.notify();
                }))
        };

        let style = confirm.style.clone();
        let use_now = confirm.use_now;
        let title = if style.is_some() { "Draw All Art in a Style" } else { "Generate Art for Cards Without Art" };
        let plural = if count == 1 { "" } else { "s" };
        let intro = match &style {
            Some(_) => format!("{count} card face{plural} to draw:"),
            None => format!("{count} card face{plural} with missing or placeholder art:"),
        };
        let body = div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title))
            .children(style_picker)
            .child(bar)
            .children(filter_choice)
            .when(count == 0, |el| {
                el.child(muted(if confirm.filter.is_some() {
                    "No eligible faces match the filter. Change it or select all eligible faces above.".into()
                } else if style.is_some() {
                    "No cards to draw: none wants art.".into()
                } else {
                    "Every card has art: none is left with only placeholder art or none at all.".into()
                }))
            })
            .when(count > 0, |el| {
                el.child(div().child(intro))
                    .child(div().flex().flex_col().pl_3().text_color(colors.text_muted).children(
                        names.into_iter().map(|name| {
                            div().overflow_hidden().whitespace_nowrap().text_ellipsis().child(format!("· {name}"))
                        }),
                    ))
                    .child(muted(format!("One image each with {model_line}.")))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .text_color(colors.text_muted)
                            .child("At once:")
                            .child(step("batch-fewer", "−", -1))
                            .child(div().text_color(colors.text).child(confirm.parallel.to_string()))
                            .child(step("batch-more", "+", 1))
                            .child(format!("· {images} image{}, {estimate}", if images == 1 { "" } else { "s" })),
                    )
                    .when(self.art_backend.has_image_allowance() && images > batch::ALLOWANCE_NOTE_AFTER, |el| {
                        el.child(muted(batch::ALLOWANCE_NOTE.into()))
                    })
                    .when(without_prompt > 0, |el| {
                        el.child(div().child(format!(
                            "{without_prompt} of them ha{} no art_prompt:",
                            if without_prompt == 1 { "s" } else { "ve" }
                        )))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(match crate::ai_gate::hint(crate::ai_gate::Need::Text, cx) {
                                    Some(hint) => crate::ai_gate::lock(
                                        radio(
                                            "batch-prompts-agent",
                                            false,
                                            "✦ Ask the agent to write them first".into(),
                                        ),
                                        hint,
                                    ),
                                    None => choice(
                                        "batch-prompts-agent",
                                        PromptChoice::Agent,
                                        "Ask the agent to write them first, in one request (recommended)".into(),
                                    ),
                                })
                                .child(choice(
                                    "batch-prompts-card",
                                    PromptChoice::FromCard,
                                    "Draw from the name, type line and flavor text".into(),
                                ))
                                .child(choice("batch-prompts-skip", PromptChoice::Skip, "Skip them".into())),
                        )
                    })
                    .when(style.is_some(), |el| {
                        el.child(
                            Switch::new("batch-use-now")
                                .checked(use_now)
                                .label("Use the new art right away")
                                .on_click(cx.listener(|this, on: &bool, _, cx| this.set_batch_use_now(*on, cx))),
                        )
                    })
                    .child(muted(match &style {
                        Some(_) if !use_now => "Each image is a new version only: every card keeps the art it \
                                                shows and prints; pick a new version in the card's Art versions. \
                                                One step in the history each."
                            .into(),
                        Some(_) => "Each image is a new version and the card's art (shown and printed) as it \
                                    arrives; a card whose image fails keeps its art. One step in the history each."
                            .into(),
                        None => "Each image is a new version, the card's art (shown and printed), and one step in \
                                 the history."
                            .into(),
                    }))
            });
        let buttons = div()
            .flex_none()
            .flex()
            .flex_row()
            .justify_end()
            .gap_2()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(colors.border_variant)
            .child(
                button("batch-cancel", if count == 0 { "Close".into() } else { "Cancel".into() }, count == 0).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.batch.confirm = None;
                        cx.notify();
                    }),
                ),
            )
            .when(images > 0, |el| {
                let locked = crate::ai_gate::hint(crate::ai_gate::Need::Image, cx);
                el.child(
                    button(
                        "batch-start",
                        format!(
                            "{}Generate {images} image{}",
                            if locked.is_some() { "✦ " } else { "" },
                            if images == 1 { "" } else { "s" }
                        ),
                        true,
                    )
                    .map(|start| match locked {
                        Some(hint) => crate::ai_gate::lock(start, hint),
                        None => start.on_click(cx.listener(|this, _, window, cx| this.start_missing_art(window, cx))),
                    }),
                )
            });
        Some(
            div()
                .id("batch-confirm-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .bg(hsla(0., 0., 0., 0.35))
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.batch.confirm = None;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .w(px(800.))
                        .max_w(relative(0.94))
                        .max_h(relative(0.92))
                        .flex()
                        .flex_col()
                        .bg(colors.panel_background)
                        .border_1()
                        .border_color(colors.border)
                        .rounded(px(8.))
                        .shadow_lg()
                        .text_size(theme::TEXT_UI_SIZE)
                        .text_color(colors.text)
                        .child(div().id("batch-confirm-scroll").min_h_0().overflow_y_scroll().child(body))
                        .child(buttons),
                ),
        )
    }

    /// The batch's progress for the status bar; a click opens its panel.
    pub(super) fn render_batch_status(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let run = self.batch.run.as_ref()?;
        let colors = theme::colors(cx);
        let label = if run.waiting_for_agent {
            "Art: the agent is writing prompts…".to_string()
        } else {
            match self.batch_note(run, std::time::Instant::now()) {
                Some(note) => format!("{} · {note}", run.batch.status_line()),
                None => run.batch.status_line(),
            }
        };
        let failed = run.batch.counts().failed > 0;
        Some(
            div()
                .id("batch-status")
                .px_1p5()
                .rounded(px(4.))
                .whitespace_nowrap()
                .text_color(if failed { colors.error } else { colors.text })
                .when(run.panel_open, |el| el.bg(colors.ghost_element_selected))
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(run) = &mut this.batch.run {
                        run.panel_open = !run.panel_open;
                    }
                    cx.notify();
                }))
                .child(label),
        )
    }

    /// Every card of the batch with its result, Cancel all and Retry.
    pub(super) fn render_batch_panel(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let run = self.batch.run.as_ref().filter(|run| run.panel_open)?;
        let colors = theme::colors(cx);
        let counts = run.batch.counts();
        let finished = run.batch.is_finished() && !run.waiting_for_agent;
        let button = |id: &'static str, label: String| {
            div()
                .id(id)
                .px_2()
                .rounded(px(4.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.element_background)
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .child(label)
        };
        let now = std::time::Instant::now();
        let gate_waiting = crate::art::gate::global().waiting();
        let backend = self.art_backend.name();
        let rows = run.batch.items.iter().enumerate().map(|(ix, item)| {
            // A run that has stalled says what it waits on.
            let wait = item
                .started
                .and_then(|started| batch::Wait::of(now - started, run.batch.stall_after(), gate_waiting))
                .map_or_else(|| "drawing…".to_string(), |wait| wait.describe(backend));
            let (mark, detail, color) = match &item.status {
                Status::Pending if run.waiting_for_agent => {
                    ("·", "waiting for its prompt".to_string(), colors.text_placeholder)
                }
                Status::Pending => ("·", "waiting".to_string(), colors.text_placeholder),
                Status::Running => ("◌", wait, colors.text_accent),
                Status::Done(art) => ("✓", art.clone(), colors.text_muted),
                Status::Failed(err) => ("✕", err.clone(), colors.error),
                Status::Cancelled => ("–", "canceled".to_string(), colors.text_placeholder),
            };
            let path = item.card.clone();
            div()
                .id(("batch-item", ix))
                .flex()
                .flex_row()
                .gap_2()
                .px_3()
                .py_0p5()
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| this.open_path(path.clone(), window, cx)))
                .child(div().w(px(12.)).flex_none().text_color(color).child(mark))
                .child(div().flex_none().text_color(colors.text).child(item.name.clone()))
                .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_color(color).child(detail))
        });
        Some(
            div()
                .absolute()
                .right(px(8.))
                .bottom(px(30.))
                .w(px(420.))
                .max_h(px(420.))
                .flex()
                .flex_col()
                .bg(colors.panel_background)
                .border_1()
                .border_color(colors.border)
                .rounded(px(8.))
                .shadow_lg()
                .occlude()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .border_b_1()
                        .border_color(colors.border_variant)
                        .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child({
                            let title = match &run.style {
                                Some(style) => {
                                    format!("All art in {style} · {} of {}", counts.done, run.batch.items.len())
                                }
                                None => {
                                    format!("Art for cards without art · {} of {}", counts.done, run.batch.items.len())
                                }
                            };
                            match self.batch_note(run, now) {
                                Some(note) => format!("{title} · {note}"),
                                None => title,
                            }
                        }))
                        .when(!finished, |el| {
                            el.child(
                                button("batch-cancel-all", "Cancel all".into())
                                    .on_click(cx.listener(|this, _, _, cx| this.cancel_batch(cx))),
                            )
                        })
                        .when(counts.failed + counts.cancelled > 0 && !run.waiting_for_agent, |el| {
                            el.child(crate::ai_gate::gate(
                                button("batch-retry", format!("Retry {}", counts.failed + counts.cancelled)),
                                crate::ai_gate::Need::Image,
                                cx,
                                cx.listener(|this, _, window, cx| this.retry_batch(window, cx)),
                            ))
                        })
                        .child(
                            button("batch-close", if finished { "Done".into() } else { "Hide".into() })
                                .on_click(cx.listener(|this, _, _, cx| this.close_batch_panel(cx))),
                        ),
                )
                .child(div().id("batch-items").flex().flex_col().py_1().overflow_y_scroll().children(rows))
                .when(!run.skipped.is_empty(), |el| {
                    el.child(
                        div()
                            .px_3()
                            .py_1()
                            .border_t_1()
                            .border_color(colors.border_variant)
                            .text_color(colors.text_placeholder)
                            .child(format!("Skipped (no art_prompt): {}", run.skipped.join(", "))),
                    )
                }),
        )
    }
}
