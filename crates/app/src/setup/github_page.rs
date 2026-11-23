//! The Connect GitHub page: why, then the steps (sign in, share this set,
//! open a set from GitHub), each with its status and the button that opens
//! the GitHub dialog for it.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::*;

use super::page::{self, column, link, status_line};
use super::{SetupEvent, SetupView};
use crate::github::dialog::Mode;
use crate::theme;

const INTRO: &str = "GitHub keeps a copy of your sets online: a backup of every change, sets you can share \
     with friends to design together (the app syncs and merges your edits), and sets you can open from GitHub \
     on another computer. It's free; signing in takes a minute in the browser.";

const DOCS: &str = "https://github.com/fc-io/mtg-ai-set-creator/blob/main/docs/github.md";

impl SetupView {
    pub(super) fn render_github(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let account = crate::github::account::get(cx);
        let signed_in = account.signed_in;
        let shared = card::history::is_shared(&self.root);
        let button = |id: &'static str, label: &'static str, mode: fn() -> Mode, cx: &mut Context<Self>| {
            Button::new(id)
                .label(label)
                .primary()
                .small()
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(SetupEvent::GitHub(mode()))))
        };
        let sign_in_status = match (&account.error, signed_in) {
            (Some(err), true) => (false, format!("Signed in, but GitHub didn't answer: {err}")),
            (_, true) => (true, format!("Signed in as {}", account.label())),
            (_, false) => (false, "Not signed in".into()),
        };
        let sign_in = page::card(
            "1. Sign in with GitHub",
            "The app opens github.com in your browser with a code to enter. No password is given to the app.",
            false,
            status_line(Some(sign_in_status), cx),
            &["Click Sign in with GitHub", "Enter the code on github.com and allow the app"],
            vec![
                button(
                    "setup-github-sign-in",
                    if signed_in { "Switch Account…" } else { "Sign in with GitHub…" },
                    || Mode::SignIn,
                    cx,
                )
                .into_any_element(),
            ],
            cx,
        );
        let share_status = if shared {
            (true, "This set is shared on GitHub".to_string())
        } else {
            (false, "This set isn't on GitHub yet".to_string())
        };
        let share = page::card(
            "2. Share this set",
            "Makes a private repository for the set, or uses one you name, and keeps it in sync.",
            false,
            status_line(Some(share_status), cx),
            &["Click Share This Set and pick a name", "Invite friends from GitHub ▸ Invite…"],
            vec![
                button("setup-github-share", "Share This Set…", || Mode::Share, cx)
                    .disabled(!signed_in)
                    .into_any_element(),
            ],
            cx,
        );
        let open = page::card(
            "3. Open a set from GitHub",
            "A set someone shared with you, or your own on another computer.",
            false,
            div(),
            &["Click Open from GitHub and pick the repository"],
            vec![
                button("setup-github-open", "Open from GitHub…", || Mode::Open, cx)
                    .disabled(!signed_in)
                    .into_any_element(),
            ],
            cx,
        );
        let footer = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .child("The GitHub menu has these too, and Settings ▸ GitHub signs out."),
            )
            .child(
                link("setup-github-docs", "How sharing and syncing work (docs/github.md)", cx)
                    .on_click(|_, _, cx| cx.open_url(DOCS))
                    .test_support(),
            )
            .into_any_element();
        column(
            "setup-github",
            super::SetupPage::GitHub.title(),
            INTRO,
            self.note.clone(),
            vec![sign_in, share, open, footer],
            cx,
        )
    }
}
