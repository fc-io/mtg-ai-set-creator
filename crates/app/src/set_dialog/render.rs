//! Drawing the new set dialog: a panel like the GitHub dialog's, the name
//! (and Duplicate Set…'s code), where it goes, sharing and invitations,
//! and what is under way or went wrong.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Kind, SetDialog, SetDialogEvent, tilde};
use crate::github::account;
use crate::theme;

/// A small gray line.
fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_size(theme::TEXT_UI_SM_SIZE).text_color(theme::colors(cx).text_muted).child(text.into())
}

fn label(text: &'static str, cx: &App) -> Div {
    div().w(px(56.)).flex_none().text_color(theme::colors(cx).text_muted).child(text)
}

fn row() -> Div {
    div().flex().flex_row().items_center().gap_2()
}

impl SetDialog {
    fn render_fields(&self, cx: &mut Context<Self>) -> Div {
        let duplicate = matches!(self.kind, Kind::Duplicate(_));
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(row().child(label("Name", cx)).child(div().flex_1().child(Input::new(&self.name_input).small())))
            .when(duplicate, |el| {
                el.child(
                    row()
                        .child(label("Code", cx))
                        .child(div().w(px(96.)).child(Input::new(&self.code_input).small()))
                        .child(note(
                            if matches!(&self.kind,Kind::Duplicate(o) if o.magic) {
                                "Use a free code, different from the original."
                            } else {
                                "On the collector line; it can be the original's."
                            },
                            cx,
                        )),
                )
            })
            .child(note(format!("Saved in {}", tilde(&self.target(cx))), cx).pl(px(64.)))
    }

    fn render_sharing(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let signed_in = account::get(cx).signed_in;
        let sharing = self.sharing(cx);
        let invites = self.invites.iter().enumerate().map(|(ix, login)| {
            row().pl(px(24.)).child(div().flex_1().text_color(colors.text).child(login.clone())).child(
                Button::new(("set-dialog-uninvite", ix))
                    .label("Remove")
                    .ghost()
                    .xsmall()
                    .disabled(!sharing)
                    .on_click(cx.listener(move |this, _, _, cx| this.remove_invite(ix, cx))),
            )
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .pt_1()
            .child(
                Checkbox::new("set-dialog-share")
                    .label("Share on GitHub as a new repository")
                    .checked(sharing)
                    .disabled(!signed_in)
                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                        this.share = *on;
                        cx.notify();
                    })),
            )
            .child(
                note(
                    if signed_in {
                        "A private repository named after the set; nothing links it to the original's."
                    } else {
                        "Sign in to GitHub to share it (GitHub ▸ Sign In…)."
                    },
                    cx,
                )
                .pl(px(24.)),
            )
            .child(
                div().pt_1().text_color(if sharing { colors.text } else { colors.text_muted }).child("Invite people"),
            )
            .child(
                row()
                    .pl(px(24.))
                    .child(div().flex_1().child(Input::new(&self.invite_input).small().disabled(!sharing)))
                    .child(
                        Button::new("set-dialog-invite")
                            .label("Add")
                            .small()
                            .disabled(!sharing)
                            .on_click(cx.listener(|this, _, window, cx| this.add_invite(window, cx))),
                    ),
            )
            .children(invites)
            .when(self.invites.is_empty(), |el| {
                el.child(note("GitHub emails each an invitation once the repository is made.", cx).pl(px(24.)))
            })
    }

    fn render_buttons(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.busy.is_some();
        let buttons = if self.report.is_some() {
            vec![
                Button::new("set-dialog-done")
                    .label("Close")
                    .primary()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SetDialogEvent::Dismiss))),
            ]
        } else {
            vec![
                Button::new("set-dialog-cancel")
                    .label("Cancel")
                    .ghost()
                    .disabled(busy)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SetDialogEvent::Dismiss))),
                Button::new("set-dialog-create")
                    .label(if matches!(self.kind, Kind::Duplicate(_)) { "Duplicate" } else { "Create" })
                    .primary()
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.create(cx))),
            ]
        };
        div().flex().flex_row().justify_end().gap_2().px_4().pb_3().children(buttons)
    }
}

impl Render for SetDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let intro = match &self.kind {
            Kind::New => None,
            Kind::FromSample => Some("A fresh copy of the newest sample set, as a set of your own.".to_string()),
            Kind::Duplicate(original) if original.magic => Some(format!(
                "Make an editable, local copy of “{}” with a different code. The original, its updates and your decks stay separate. Copies of Magic sets can't be shared on GitHub.",
                original.name
            )),
            Kind::Duplicate(original) => Some(format!(
                "A copy of “{}”: its cards, art, template, lore, keywords, print runs and goals, with a history of \
                 its own. Review threads stay with the original, which is left as it is.",
                original.name
            )),
        };
        let report = self.report.clone().map(|lines| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_color(colors.text).child("The set is made and open, but some invitations failed:"))
                .children(lines.into_iter().map(|line| div().text_color(colors.error).child(line)))
                .child(note("Try them again with GitHub ▸ Invite People….", cx))
        });
        div()
            .id("set-dialog")
            .key_context("SetDialog")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::on_key))
            .w(px(500.))
            .flex()
            .flex_col()
            .bg(colors.panel_background)
            .border_1()
            .border_color(colors.border)
            .rounded(px(8.))
            .shadow_lg()
            .overflow_hidden()
            .text_size(theme::TEXT_UI_SIZE)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(div().flex_1().text_color(colors.text).font_weight(FontWeight::SEMIBOLD).child(self.title()))
                    .child(
                        Button::new("set-dialog-close")
                            .label("×")
                            .ghost()
                            .xsmall()
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(SetDialogEvent::Dismiss))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .px_4()
                    .py_3()
                    .children(intro.map(|intro| note(intro, cx)))
                    .map(|el| match report {
                        Some(report) => el.child(report),
                        None => el
                            .child(self.render_fields(cx))
                            .when(matches!(&self.kind, Kind::Duplicate(original) if !original.magic), |el| {
                                el.child(self.render_sharing(cx))
                            }),
                    })
                    .children(self.busy.clone().map(|busy| div().text_color(colors.text_accent).child(busy)))
                    .children(self.error.clone().map(|error| div().text_color(colors.error).child(error))),
            )
            .child(self.render_buttons(cx))
    }
}
