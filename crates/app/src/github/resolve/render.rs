//! Drawing the Resolve changes page: a header with what's left and the
//! two ways out, a card per file (its sentence, its choices), and a note
//! for people who'd rather merge with their own tools. The values are
//! selectable text ([`crate::selectable`]).

use crate::zoom::pt;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sync::conflict::{Kind, Resolution};
use sync::merge::{Side, show};

use super::{Ai, FileView, ResolveEvent, ResolveView};
use crate::theme;

const OK: u32 = 0xa1c181;
const WARN: u32 = 0xdec184;
/// Mine and theirs, tinted as Zed's diff (blue, green).
const MINE: u32 = 0x61afef;
const THEIRS: u32 = 0x98c379;

fn row() -> Div {
    div().flex().flex_row().items_center().gap_2()
}

fn small(text: impl Into<SharedString>, color: Hsla) -> Div {
    div().text_size(theme::TEXT_UI_SM_SIZE).text_color(color).child(text.into())
}

/// A choice button: filled when it's the one chosen.
fn choice(id: impl Into<ElementId>, label: &'static str, chosen: bool) -> Button {
    let button = Button::new(id).label(label).xsmall();
    if chosen { button.primary() } else { button.outline() }
}

/// A value in a box, colored by side, selectable.
fn value_box(id: impl Into<ElementId>, text: String, color: u32, cx: &App) -> Div {
    let colors = theme::colors(cx);
    div()
        .flex_1()
        .min_w_0()
        .px_2()
        .py_1()
        .rounded(pt(4.))
        .border_l_2()
        .border_color(rgb(color))
        .bg(colors.element_background)
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text)
        .child(crate::selectable::text(id, text))
}

impl ResolveView {
    fn render_fields(&self, ix: usize, file: &FileView, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let Some(merge) = &file.merge else { return div() };
        let chosen = self.file_state(ix).map(|state| state.fields.clone()).unwrap_or_default();
        let auto: Vec<String> = merge
            .changes
            .iter()
            .filter(|change| !change.is_conflict())
            .map(|change| {
                let who = match change.automatic() {
                    _ if change.mine_changed() && change.theirs_changed() => "both of you, the same way".to_string(),
                    Some(Side::Mine) => "you".to_string(),
                    _ => file.who.clone(),
                };
                format!("{} ({who})", change.path.label())
            })
            .collect();
        let rows: Vec<AnyElement> = merge
            .conflicts()
            .enumerate()
            .map(|(field_ix, change)| {
                let key = change.path.to_string();
                let picked = chosen.get(&key).copied();
                let (mine_key, theirs_key) = (key.clone(), key.clone());
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .py_1()
                    .child(
                        row().child(div().flex_1().text_color(colors.text).child(change.path.label())).child(
                            small(format!("was: {}", show(change.base.as_ref())), colors.text_placeholder)
                                .max_w(pt(320.))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis(),
                        ),
                    )
                    .child(
                        row()
                            .items_start()
                            .child(value_box(
                                ("resolve-mine", ix * 1000 + field_ix),
                                show(change.mine.as_ref()),
                                MINE,
                                cx,
                            ))
                            .child(value_box(
                                ("resolve-theirs", ix * 1000 + field_ix),
                                show(change.theirs.as_ref()),
                                THEIRS,
                                cx,
                            )),
                    )
                    .child(
                        row()
                            .child(
                                choice(
                                    ("resolve-field-mine", ix * 1000 + field_ix),
                                    "Keep Mine",
                                    picked == Some(Side::Mine),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.choose_field(ix, mine_key.clone(), Side::Mine, cx)
                                })),
                            )
                            .child(
                                choice(
                                    ("resolve-field-theirs", ix * 1000 + field_ix),
                                    "Keep Theirs",
                                    picked == Some(Side::Theirs),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.choose_field(ix, theirs_key.clone(), Side::Theirs, cx)
                                })),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                row()
                    .child(div().flex_1().child(small("Yours", rgb(MINE).into())))
                    .child(div().flex_1().child(small(format!("{}'s", file.who), rgb(THEIRS).into()))),
            )
            .children(rows)
            .when(!auto.is_empty(), |el| {
                el.child(small(format!("Merged by themselves: {}", auto.join(", ")), colors.text_muted))
            })
    }

    fn render_texts(&self, file: &FileView, cx: &mut Context<Self>) -> Div {
        let cut = |text: &Option<String>| {
            let text = text.clone().unwrap_or_else(|| "(deleted)".into());
            let lines: Vec<&str> = text.lines().take(14).collect();
            let more = text.lines().count() > 14;
            format!("{}{}", lines.join("\n"), if more { "\n…" } else { "" })
        };
        row()
            .items_start()
            .child(
                value_box(SharedString::from(format!("resolve-mine-{}", file.path)), cut(&file.mine), MINE, cx)
                    .font_family(theme::BUFFER_FONT_FAMILY),
            )
            .child(
                value_box(SharedString::from(format!("resolve-theirs-{}", file.path)), cut(&file.theirs), THEIRS, cx)
                    .font_family(theme::BUFFER_FONT_FAMILY),
            )
    }

    /// A merged text set aside with earlier choices (`FileConflict::draft`),
    /// while the file isn't settled: shown, with a button to use it.
    fn render_draft(&self, ix: usize, cx: &mut Context<Self>) -> Option<Div> {
        let colors = theme::colors(cx);
        let file = self.file_state(ix).filter(|file| file.resolution.is_none())?;
        let draft = file.draft.clone()?;
        let shown: Vec<&str> = draft.lines().take(14).collect();
        let more = if draft.lines().count() > 14 { "\n…" } else { "" };
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(small(
                    "A merged text made earlier for this file was set aside with the choices (the app can't tell it \
                     made it): check it before using it.",
                    colors.text_muted,
                ))
                .child(
                    value_box(
                        SharedString::from(format!("resolve-draft-{}", file.path)),
                        format!("{}{more}", shown.join("\n")),
                        MINE,
                        cx,
                    )
                    .font_family(theme::BUFFER_FONT_FAMILY),
                )
                .child(row().child(
                    Button::new(("resolve-draft-use", ix)).label("Use This Text").outline().xsmall().on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.choose(ix, Resolution::Merged(draft.clone()), window, cx)
                        }),
                    ),
                )),
        )
    }

    fn render_images(&self, file: &FileView, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let picture = |path: &Option<std::path::PathBuf>, label: String, color: u32, cx: &App| {
            div().flex().flex_col().gap_1().child(small(label, rgb(color).into())).child(match path {
                Some(path) => crate::live_image::file_img(path.clone(), cx)
                    .w(pt(220.))
                    .h(pt(160.))
                    .object_fit(ObjectFit::Contain)
                    .into_any_element(),
                None => div().w(pt(220.)).h(pt(160.)).bg(colors.element_background).into_any_element(),
            })
        };
        row().items_start().gap_4().child(picture(&file.images.0, "Yours".into(), MINE, cx)).child(picture(
            &file.images.1,
            format!("{}'s", file.who),
            THEIRS,
            cx,
        ))
    }

    /// The file-wide choices for its kind.
    fn render_choices(&self, ix: usize, file: &FileView, cx: &mut Context<Self>) -> Div {
        let resolution = self.file_state(ix).and_then(|state| state.resolution.clone());
        let is = |wanted: Resolution| resolution.as_ref() == Some(&wanted);
        let pick = |id: &'static str, label: &'static str, wanted: Resolution, cx: &mut Context<Self>| {
            let chosen = is(wanted.clone());
            choice((id, ix), label, chosen)
                .on_click(cx.listener(move |this, _, window, cx| this.choose(ix, wanted.clone(), window, cx)))
        };
        let ai_ok = Self::ai_on(cx) && self.ai_mergeable(ix) && !matches!(file.ai, Ai::Running(_));
        match file.kind {
            Kind::Fields | Kind::Text => row()
                .child(pick(
                    "resolve-mine",
                    if file.kind == Kind::Fields { "Keep All Mine" } else { "Keep Mine" },
                    Resolution::Mine,
                    cx,
                ))
                .child(pick(
                    "resolve-theirs",
                    if file.kind == Kind::Fields { "Keep All Theirs" } else { "Keep Theirs" },
                    Resolution::Theirs,
                    cx,
                ))
                .when(ai_ok, |el| {
                    el.child(
                        Button::new(("resolve-ai", ix))
                            .label("✦ Let AI Merge")
                            .outline()
                            .xsmall()
                            .on_click(cx.listener(move |this, _, window, cx| this.ask_ai(ix, window, cx))),
                    )
                })
                // Without an AI: the same place, locked ([`crate::ai_gate`]).
                .when(!Self::ai_on(cx) && self.ai_mergeable(ix), |el| {
                    let colors = theme::colors(cx);
                    let locked = div()
                        .id(("resolve-ai-locked", ix))
                        .px_2()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(colors.border)
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .child("✦ Let AI Merge");
                    el.child(crate::ai_gate::lock(locked, crate::ai_gate::TEXT_HINT))
                }),
            Kind::Binary => row()
                .child(pick("resolve-mine", "Keep Mine", Resolution::Mine, cx))
                .child(pick("resolve-theirs", "Keep Theirs", Resolution::Theirs, cx))
                .when(file.images.1.is_some(), |el| {
                    el.child(pick("resolve-both", "Keep Both", Resolution::KeepBoth, cx))
                }),
            Kind::DeletedByMe => row()
                .child(pick("resolve-restore", "Restore It (With Their Changes)", Resolution::Restore, cx))
                .child(pick("resolve-delete", "Keep It Deleted", Resolution::Delete, cx)),
            Kind::DeletedByThem => row()
                .child(pick("resolve-restore", "Keep It (With My Changes)", Resolution::Restore, cx))
                .child(pick("resolve-delete", "Delete It", Resolution::Delete, cx)),
        }
    }

    fn render_ai(&self, ix: usize, file: &FileView, cx: &mut Context<Self>) -> Option<Div> {
        let colors = theme::colors(cx);
        match &file.ai {
            Ai::Idle => None,
            Ai::Running(_) => Some(small("✦ Asking the agent to merge the two versions…", colors.text_accent)),
            Ai::Failed(err) => Some(small(format!("The AI merge didn't work: {err}"), colors.error)),
            Ai::Preview(editor) => Some(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded(pt(6.))
                    .border_1()
                    .border_color(colors.text_accent)
                    .child(small("✦ The AI's merge: check it, edit it if you like, then accept", colors.text_accent))
                    .child(
                        div()
                            .font_family(theme::BUFFER_FONT_FAMILY)
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .child(crate::textarea_keys::textarea(editor)),
                    )
                    .child(
                        row()
                            .child(
                                Button::new(("resolve-ai-accept", ix))
                                    .label("Accept")
                                    .primary()
                                    .xsmall()
                                    .on_click(cx.listener(move |this, _, window, cx| this.accept_ai(ix, window, cx))),
                            )
                            .child(
                                Button::new(("resolve-ai-reject", ix))
                                    .label("Reject")
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(move |this, _, _, cx| this.reject_ai(ix, cx))),
                            ),
                    ),
            ),
        }
    }

    /// "✦ Let AI Merge All", or its progress with Cancel.
    fn render_merge_all(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        match &self.merge_all {
            Some(all) => row().child(small(all.label(), colors.text_accent)).child(
                Button::new("resolve-ai-all-cancel")
                    .label("Cancel")
                    .ghost()
                    .xsmall()
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_merge_all(cx))),
            ),
            None => {
                let left = self.merge_all_queue().len();
                row()
                    .child(
                        Button::new("resolve-ai-all")
                            .label("✦ Let AI Merge All")
                            .outline()
                            .xsmall()
                            .disabled(left == 0)
                            .on_click(cx.listener(|this, _, window, cx| this.merge_all(window, cx))),
                    )
                    .child(small(
                        match left {
                            0 => "Every card file is settled or has a merge to review.".to_string(),
                            1 => "Asks the AI to merge the 1 card file left; you review it.".to_string(),
                            n => {
                                format!("Asks the AI to merge the {n} card files left, two at a time; you review each.")
                            }
                        },
                        colors.text_muted,
                    ))
            }
        }
    }

    fn render_file(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let file = &self.files[ix];
        let resolved = self.is_resolved(ix);
        let resolution = self.file_state(ix).and_then(|state| state.resolution.clone());
        let merged = matches!(resolution, Some(Resolution::Merged(_)));
        let body = match file.kind {
            Kind::Fields if resolution.is_none() => self.render_fields(ix, file, cx),
            Kind::Text if resolution.is_none() => self.render_texts(file, cx),
            Kind::Binary => self.render_images(file, cx),
            _ => div(),
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(pt(8.))
            .border_1()
            .border_color(if resolved { colors.border_variant } else { rgb(WARN).into() })
            .bg(colors.panel_background)
            .child(
                row()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(colors.text)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(file.description.clone()),
                    )
                    .child(if resolved {
                        small("✓ settled", rgb(OK).into())
                    } else {
                        small("to decide", rgb(WARN).into())
                    })
                    .when(resolved, |el| {
                        el.child(
                            Button::new(("resolve-reopen", ix))
                                .label("Change")
                                .ghost()
                                .xsmall()
                                .on_click(cx.listener(move |this, _, _, cx| this.reopen(ix, cx))),
                        )
                    }),
            )
            .child(small(sync::app_dir::clean(&file.path, sync::app_dir::NOTED_CHARS), colors.text_placeholder))
            .when(merged, |el| el.child(small("Using the merge you accepted.", colors.text_muted)))
            .children(self.render_draft(ix, cx))
            .child(body)
            .children(self.render_ai(ix, file, cx))
            .child(self.render_choices(ix, file, cx))
            .into_any_element()
    }
}

impl Render for ResolveView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let total = self.files.len();
        let settled = self.settled();
        let them = self.state.as_ref().map(|state| state.their_name.clone()).unwrap_or_else(|| "they".into());
        let files: Vec<AnyElement> = (0..total).map(|ix| self.render_file(ix, cx)).collect();
        let root = self.root.display().to_string();
        div()
            .id("resolve")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .bg(colors.editor_background)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .max_w(pt(900.))
                    .mx_auto()
                    .px_8()
                    .py_6()
                    .child(
                        row()
                            .child(div().flex_1().text_xl().text_color(colors.text).child("Resolve changes"))
                            .child(
                                Button::new("resolve-later")
                                    .label("Resolve Later")
                                    .ghost()
                                    .small()
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ResolveEvent::Later))),
                            )
                            .child(
                                Button::new("resolve-force")
                                    .label("Force Sync…")
                                    .ghost()
                                    .small()
                                    .disabled(self.finishing || total == 0)
                                    .tooltip("Last resort: keep one side's version of every file here")
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ResolveEvent::ForceSync))),
                            )
                            .child(
                                Button::new("resolve-finish")
                                    .label(if self.finishing { "Syncing…" } else { "Finish and Sync" })
                                    .primary()
                                    .small()
                                    .disabled(self.finishing || total == 0 || settled < total)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.finishing = true;
                                        cx.emit(ResolveEvent::Finish);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(small(
                        if total == 0 {
                            "Nothing to resolve: everything merged.".to_string()
                        } else {
                            format!(
                                "You and {them} changed the same {} at the same time. Choose what to keep: \
                             {settled} of {total} settled. Until then {} your version here and \
                             theirs on GitHub, and everything else keeps syncing (Resolve Later).",
                                if total == 1 { "file" } else { "files" },
                                if total == 1 { "it keeps" } else { "they keep" }
                            )
                        },
                        colors.text_muted,
                    ))
                    .when_some(self.notice.clone(), |el, notice| el.child(small(notice, colors.text_muted)))
                    .when_some(self.error.clone(), |el, error| el.child(small(error, colors.error)))
                    .when(self.shows_merge_all(cx), |el| el.child(self.render_merge_all(cx)))
                    .child(self.text.region(div().id("resolve-files").flex().flex_col().gap_3().children(files)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .pt_4()
                            .border_t_1()
                            .border_color(colors.border_variant)
                            .child(small("Rather use your own tools?", colors.text_muted))
                            .child(small(
                                self.kind().say(&format!(
                                    "The set is a normal Git repository: in {root}, yours is the file as it is, theirs \
                                 is in HEAD (git show HEAD:<file>). Edit the file to what you want, then choose Keep \
                                 (All) Mine here: it keeps the file as you left it."
                                )),
                                colors.text_placeholder,
                            ))
                            .child(
                                row().child(
                                    Button::new("resolve-terminal")
                                        .label("Open in Terminal")
                                        .ghost()
                                        .xsmall()
                                        .on_click(cx.listener(|this, _, _, _| this.open_terminal())),
                                ),
                            ),
                    ),
            )
    }
}
