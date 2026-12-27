//! Drawing the GitHub dialog: a panel like the set switcher's, a header
//! with the mode's title, its body, and what is under way or went wrong.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use sync::kind::Kind;

use super::{Chosen, DialogEvent, GithubDialog, Mode, parse_repo};
use crate::github::account;
use crate::theme;

const OK: u32 = 0xa1c181;
const WARN: u32 = 0xdec184;

/// A small gray line.
fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_size(theme::TEXT_UI_SM_SIZE).text_color(theme::colors(cx).text_muted).child(text.into())
}

fn heading(text: &'static str, cx: &App) -> Div {
    div()
        .pt_2()
        .text_size(theme::TEXT_UI_SIZE)
        .text_color(theme::colors(cx).text)
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

fn row() -> Div {
    div().flex().flex_row().items_center().gap_2()
}

impl GithubDialog {
    fn title(&self, cx: &App) -> &'static str {
        if self.cloning.is_some() {
            return "Open from GitHub";
        }
        // Without a git that can share, it says so in place of signing in.
        let mode = match self.then {
            Some(then) if self.needs_git() && crate::git_notice::no_sharing(cx).is_some() => then,
            _ => self.mode,
        };
        match mode {
            Mode::SignIn => "Sign in with GitHub",
            Mode::Share => "Share on GitHub",
            Mode::Open => "Open from GitHub",
            Mode::Invite => "Invite people",
            Mode::StopSharing => "Stop sharing",
            Mode::ReadOnly => "Read-only",
            Mode::Unfinished(sync::unfinished::HandOp::Merge) => "Unfinished git merge",
            Mode::Unfinished(sync::unfinished::HandOp::Rebase) => "Unfinished git rebase",
        }
    }

    fn render_sign_in(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let busy = self.busy.is_some();
        let account = account::get(cx);
        let mut body = div().flex().flex_col().gap_2();
        if account.signed_in && self.then.is_none() {
            body = body.child(div().text_color(rgb(OK)).child(format!("Signed in as {}", account.label())));
        }
        body = body.when(self.then.is_some(), |el| {
            el.child(note(self.set.kind.say("Sign in first: the set is shared through your GitHub account."), cx))
        });
        match (&self.device, account::client_id()) {
            (Some(code), _) => {
                body = body
                    .child(note("Type this code on GitHub to let the app use your account:", cx))
                    .child(
                        div()
                            .py_2()
                            .text_center()
                            .text_size(px(28.))
                            .font_family(theme::BUFFER_FONT_FAMILY)
                            .text_color(colors.text)
                            .child(code.user_code.clone()),
                    )
                    .child(
                        row().justify_center().child(
                            Button::new("github-device-open")
                                .label("Copy Code and Open GitHub")
                                .primary()
                                .on_click(cx.listener(|this, _, _, cx| this.open_device_page(cx))),
                        ),
                    )
                    .child(note(format!("Waiting for you to approve it at {}…", code.verification_uri), cx));
            }
            (None, Some(_)) => {
                body = body
                    .child(note("Signs in on github.com: you type a short code there, no password here.", cx))
                    .child(
                        row().child(
                            Button::new("github-device-start")
                                .label("Sign in with GitHub")
                                .primary()
                                .disabled(busy)
                                .on_click(cx.listener(|this, _, window, cx| this.start_device_flow(window, cx))),
                        ),
                    );
            }
            (None, None) => {
                body = body.child(note(
                    "“Sign in with GitHub” is off: the OAuth App client ID is empty (Settings ▸ GitHub). \
                     Paste a personal access token:",
                    cx,
                ));
            }
        }
        body.child(heading("Or paste a personal access token", cx))
            .child(note(
                "A classic token with the “repo” scope, or a fine-grained one with Contents and Administration \
                 (read and write) on your repositories. It is kept in the macOS Keychain.",
                cx,
            ))
            .child(
                row()
                    .child(div().flex_1().child(Input::new(&self.token_input).small()))
                    .child(
                        Button::new("github-token-save")
                            .label("Save")
                            .outline()
                            .small()
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, _, cx| this.save_token(cx))),
                    )
                    .child(
                        Button::new("github-token-new")
                            .label("Create a Token…")
                            .ghost()
                            .small()
                            .on_click(|_, _, cx| {
                                cx.open_url(
                                    "https://github.com/settings/tokens/new?scopes=repo&description=MTG%20AI%20Set%20Creator",
                                )
                            }),
                    ),
            )
            .into_any_element()
    }

    /// What the open set or format syncs with.
    pub(crate) fn shared_line(&self) -> String {
        let remote = self.set.remote.as_deref().unwrap_or_default();
        self.set.kind.say(&match sync::setup::github_slug(remote) {
            Some((owner, name)) => format!("This set syncs with {owner}/{name} on GitHub."),
            None => format!("This set syncs with {remote}."),
        })
    }

    fn render_share(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.busy.is_some();
        let kind = self.set.kind;
        if let Some(outer) = self.set.enclosing.as_ref().filter(|_| kind == Kind::Format) {
            return note(
                format!(
                    "The Play library is inside another Git repository ({}), so its formats can't be shared. Move it \
                     out of there, or point MTG_PLAY_DIR at another folder.",
                    outer.display()
                ),
                cx,
            )
            .into_any_element();
        }
        if let Some(outer) = self.set.enclosing.as_ref().filter(|_| self.copy_to.is_none()) {
            return div()
                .flex()
                .flex_col()
                .gap_2()
                .child(note(
                    format!(
                        "This set is inside another Git repository ({}), so it can't have one of its own. \
                         Share a copy instead: it goes in a folder you choose, with its history, and this \
                         window goes on in the copy. The original stays as it is.",
                        outer.display()
                    ),
                    cx,
                ))
                .child(
                    row().child(
                        Button::new("github-share-copy")
                            .label("Share a Copy…")
                            .primary()
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::ShareCopy))),
                    ),
                )
                .into_any_element();
        }
        if let Some(remote) = &self.set.remote {
            let slug = sync::setup::github_slug(remote);
            let page = slug.as_ref().map(|(owner, name)| format!("https://github.com/{owner}/{name}"));
            return div()
                .flex()
                .flex_col()
                .gap_2()
                .child(div().text_color(rgb(OK)).child(self.shared_line()))
                .child(note("Edits sync by themselves a couple of minutes after you stop; the cloud in the status bar shows how it stands.", cx))
                .child(
                    row()
                        .when_some(page, |el, page| {
                            el.child(
                                Button::new("github-share-page")
                                    .label("Open on GitHub")
                                    .outline()
                                    .small()
                                    .on_click(move |_, _, cx| cx.open_url(&page)),
                            )
                        })
                        .when(slug.is_some(), |el| {
                            el.child(
                                Button::new("github-share-invite")
                                    .label("Invite People…")
                                    .primary()
                                    .small()
                                    .on_click(cx.listener(|this, _, window, cx| this.enter(Mode::Invite, window, cx))),
                            )
                        })
                        .when(kind == Kind::Format, |el| {
                            el.child(
                                Button::new("github-share-stop").label("Stop Sharing…").ghost().small().on_click(
                                    cx.listener(|this, _, window, cx| this.enter(Mode::StopSharing, window, cx)),
                                ),
                            )
                        }),
                )
                .into_any_element();
        }
        let owner = account::get(cx).user.map(|user| user.login).unwrap_or_else(|| "your account".into());
        div()
            .flex()
            .flex_col()
            .gap_2()
            .when_some(self.copy_to.as_ref(), |el, to| {
                el.child(note(
                    format!(
                        "A copy goes to {}, with its history; this window then works in the copy. \
                         The original stays as it is.",
                        to.display()
                    ),
                    cx,
                ))
            })
            .child(note(
                format!("“{}” goes to a repository under {owner}, with its whole history. Only people you invite can see it.", self.set.name),
                cx,
            ))
            .when(!self.set.magic_sets.is_empty(), |el| {
                let sets = self.set.magic_sets.join(", ");
                let say = format!(
                    "{sets}: real Magic cards can't be republished, so they aren't uploaded. Whoever opens the \
                     format adds the same from Scryfall in their own app."
                );
                el.child(note(say, cx))
            })
            .when(kind == Kind::Format, |el| {
                el.child(note(
                    "Its decks go with it. They name cards by their set, so whoever opens it needs the sets too: share \
                     those from their own windows.",
                    cx,
                ))
            })
            .child(heading("Create a new repository", cx))
            .child(
                row()
                    .child(div().flex_1().child(Input::new(&self.name_input).small()))
                    .child(
                        Switch::new("github-share-private")
                            .checked(self.private)
                            .label("Private")
                            .on_click(cx.listener(|this, on: &bool, _, cx| {
                                this.private = *on;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("github-share-create")
                            .label("Create and Share")
                            .primary()
                            .small()
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, window, cx| this.create(window, cx))),
                    ),
            )
            .child(heading("Or use a repository you already have", cx))
            .child(note(kind.say("An empty one, or one with this set in it: what's there is merged with this set."), cx))
            .child(
                row().child(div().flex_1().child(Input::new(&self.link_input).small())).child(
                    Button::new("github-share-link")
                        .label("Link")
                        .outline()
                        .small()
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| this.link(cx))),
                ),
            )
            .into_any_element()
    }

    fn render_open(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let busy = self.busy.is_some();
        // Invitations to other repositories show with them, behind "Show
        // all repositories".
        let invitations: Vec<AnyElement> = self
            .invitations
            .iter()
            .filter(|invitation| invitation.kind.is_some() || self.show_all)
            .enumerate()
            .map(|(ix, invitation)| {
                let accept = invitation.clone();
                row()
                    .py_1()
                    .child(
                        div()
                            .flex_1()
                            .text_color(colors.text)
                            .child(format!("{} invited you to {}", invitation.inviter, invitation.repo)),
                    )
                    .child(
                        Button::new(("github-accept", ix))
                            .label("Accept")
                            .primary()
                            .xsmall()
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, window, cx| this.accept(accept.clone(), window, cx))),
                    )
                    .into_any_element()
            })
            .collect();
        let repos = self.repos.clone().unwrap_or_default();
        let known = repos.iter().filter(|repo| repo.kind.is_some()).count();
        let shown: Vec<_> = repos.into_iter().filter(|repo| repo.kind.is_some() || self.show_all).collect();
        let rows: Vec<AnyElement> =
            shown
                .into_iter()
                .enumerate()
                .map(|(ix, repo)| {
                    let chosen = Chosen { owner: repo.owner.clone(), name: repo.name.clone(), kind: repo.kind };
                    let updated = repo.updated.get(..10).unwrap_or_default().to_string();
                    div()
                        .id(("github-repo", ix))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .px_2()
                        .py_1()
                        .rounded(px(4.))
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    row()
                                        .child(
                                            div()
                                                .text_color(colors.text)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(repo.name.clone()),
                                        )
                                        .child(note(repo.owner.clone(), cx))
                                        .when(repo.private, |el| el.child(note("private", cx)))
                                        .when(repo.kind == Some(Kind::Format), |el| el.child(note("format", cx)))
                                        .when(repo.kind.is_none(), |el| {
                                            el.child(
                                                div()
                                                    .text_size(theme::TEXT_UI_SM_SIZE)
                                                    .text_color(rgb(WARN))
                                                    .child("no set.toml"),
                                            )
                                        }),
                                )
                                .when(!repo.description.is_empty(), |el| {
                                    el.child(
                                        note(repo.description.clone(), cx)
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis(),
                                    )
                                }),
                        )
                        .child(note(updated, cx))
                        .child(
                            Button::new(("github-open-repo", ix))
                                .label(if repo.kind == Some(Kind::Format) { "Open" } else { "Open…" })
                                .outline()
                                .xsmall()
                                .disabled(busy)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.check_then_open(chosen.clone(), window, cx)
                                })),
                        )
                        .into_any_element()
                })
                .collect();
        let loaded = self.repos.is_some();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .when_some(self.read_only_open.clone(), |el, Chosen { owner, name, .. }| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_2()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(rgb(WARN))
                        .child(div().text_color(colors.text).child(format!(
                            "{owner}/{name} is read-only to you. You can open it read-only: your changes won't \
                             upload until the owner invites you."
                        )))
                        .child(
                            row()
                                .child(
                                    Button::new("github-open-read-only")
                                        .label("Open Read-Only…")
                                        .primary()
                                        .small()
                                        .disabled(busy)
                                        .on_click(cx.listener(|this, _, window, cx| this.open_read_only(window, cx))),
                                )
                                .child(
                                    Button::new("github-open-read-only-cancel")
                                        .label("Cancel")
                                        .ghost()
                                        .small()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.read_only_open = None;
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
            })
            .when(!invitations.is_empty(), |el| el.child(heading("Invitations", cx)).children(invitations))
            .child(row().child(div().flex_1().child(heading("Your sets and formats on GitHub", cx))).child(
                Switch::new("github-open-all").checked(self.show_all).label("Show all repositories").on_click(
                    cx.listener(|this, on: &bool, _, cx| {
                        this.show_all = *on;
                        cx.notify();
                    }),
                ),
            ))
            .child(
                div()
                    .id("github-repos")
                    .flex()
                    .flex_col()
                    .max_h(px(260.))
                    .overflow_y_scroll()
                    .when(loaded && rows.is_empty(), |el| {
                        el.child(note(
                            if known == 0 {
                                "No repositories with a set.toml or a format.toml yet. Share a set or a format, or \
                                 accept an invitation."
                            } else {
                                "None to show."
                            },
                            cx,
                        ))
                    })
                    .children(rows),
            )
            .child(note(
                "Opening downloads a set into a folder you choose and opens it, and puts a format in Play Mode ▸ \
                 Constructed; either syncs from then on.",
                cx,
            ))
            .child(
                row().child(div().flex_1().child(Input::new(&self.open_input).small())).child(
                    Button::new("github-open-typed")
                        .label("Open…")
                        .outline()
                        .small()
                        .disabled(busy || parse_repo(&self.open_input.read(cx).value()).is_none())
                        .on_click(cx.listener(|this, _, window, cx| this.open_typed(window, cx))),
                ),
            )
            .into_any_element()
    }

    fn render_invite(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let busy = self.busy.is_some();
        let Some((owner, name)) = self.slug() else {
            return note(self.set.kind.say("Share the set on GitHub first; then you can invite people to it."), cx)
                .into_any_element();
        };
        let people: Vec<AnyElement> = self
            .collaborators
            .iter()
            .map(|login| {
                row()
                    .child(div().text_color(colors.text).child(login.clone()))
                    .child(note("can edit", cx))
                    .into_any_element()
            })
            .collect();
        let pending: Vec<AnyElement> = self
            .pending
            .iter()
            .enumerate()
            .map(|(ix, invitation)| {
                let cancel = invitation.clone();
                row()
                    .child(div().text_color(colors.text).child(invitation.login.clone()))
                    .child(
                        div()
                            .flex_1()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(rgb(WARN))
                            .child("invited, not yet accepted"),
                    )
                    .child(
                        Button::new(("github-cancel-invite", ix))
                            .label("Cancel")
                            .ghost()
                            .xsmall()
                            .disabled(busy)
                            .on_click(
                                cx.listener(move |this, _, window, cx| this.cancel_invite(cancel.clone(), window, cx)),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(note(
                format!(
                    "People you invite can open {owner}/{name} with GitHub ▸ Open from GitHub… and edit it with you. \
                     GitHub emails them an invitation to accept first (they can also accept it in the app)."
                ),
                cx,
            ))
            .child(
                row().child(div().flex_1().child(Input::new(&self.invite_input).small())).child(
                    Button::new("github-invite")
                        .label("Invite")
                        .primary()
                        .small()
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| this.invite(cx))),
                ),
            )
            .when(!people.is_empty() || !pending.is_empty(), |el| el.child(heading("Who has access", cx)))
            .children(people)
            .children(pending)
            .into_any_element()
    }
}

impl GithubDialog {
    /// What stopping to share does, and its button.
    fn render_stop_sharing(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let busy = self.busy.is_some();
        let there = self.slug().map_or("its repository".to_owned(), |(owner, name)| format!("{owner}/{name}"));
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().text_color(colors.text).child(format!("Stop syncing “{}” with {there}?", self.set.name)))
            .child(note(
                format!(
                    "It stays here with its decks and every version, as a format of this computer alone. {there} stays \
                     on GitHub as it is, and the people who have it keep it: delete it there if nobody should. Sharing \
                     it with the same repository again goes on from there."
                ),
                cx,
            ))
            .child(
                row()
                    .child(
                        Button::new("github-stop-sharing")
                            .label("Stop Sharing")
                            .primary()
                            .small()
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.error = None;
                                cx.emit(DialogEvent::StopSharing);
                            })),
                    )
                    .child(
                        Button::new("github-stop-sharing-cancel")
                            .label("Cancel")
                            .ghost()
                            .small()
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Dismiss))),
                    ),
            )
            .into_any_element()
    }

    /// Why the open set's changes don't upload, and what helps.
    fn render_unfinished(&self, op: sync::unfinished::HandOp, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let (name, how, abort) = match op {
            sync::unfinished::HandOp::Merge => ("merge", "git merge or git pull", "git merge --abort"),
            sync::unfinished::HandOp::Rebase => ("rebase", "git rebase or git pull --rebase", "git rebase --abort"),
        };
        let confirm = self.confirm_abort;
        let title = if name == "merge" { "Merge" } else { "Rebase" };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_color(colors.text)
                    .child(self.set.kind.say(&format!("A git {name} in this set's folder isn't finished."))),
            )
            .child(note(
                self.set.kind.say(&format!(
                    "Someone ran {how} in the set's folder (in a terminal or another Git app) and didn't finish \
                     it. Until it's finished or aborted, the app doesn't sync or save versions: your edits are \
                     kept in the files, and go up once it's done."
                )),
                cx,
            ))
            .child(note(
                format!(
                    "Finish it where it was started, then click I've Finished It. Or abort it: `{abort}` puts the \
                     files back as they were before the {name} began (changes it brought in are dropped)."
                ),
                cx,
            ))
            .children(confirm.then(|| {
                div().text_color(rgb(0xdec184)).child(format!(
                    "Abort the {name}? What it has done so far is discarded, and so may edits made since it began."
                ))
            }))
            .child(
                row()
                    .child(
                        Button::new("github-unfinished-abort")
                            .label(if confirm {
                                format!("Yes, Abort the {title}")
                            } else {
                                format!("Abort That {title}")
                            })
                            .outline()
                            .small()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.confirm_abort {
                                    this.confirm_abort = false;
                                    cx.emit(DialogEvent::AbortUnfinished);
                                } else {
                                    this.confirm_abort = true;
                                    this.error = None;
                                    cx.notify();
                                }
                            })),
                    )
                    .child(Button::new("github-unfinished-done").label("I've Finished It").primary().small().on_click(
                        cx.listener(|this, _, _, cx| {
                            this.error = None;
                            cx.emit(DialogEvent::RecheckUnfinished);
                        }),
                    )),
            )
            .into_any_element()
    }

    fn render_read_only(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let busy = self.busy.is_some();
        let slug = self.slug();
        let (repo, owner) = match &slug {
            Some((owner, name)) => (format!("{owner}/{name}"), owner.clone()),
            None => (self.set.kind.say("this set's repository"), "its owner".into()),
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().text_color(colors.text).child(format!("You can't upload to {repo}.")))
            .child(note(
                self.set.kind.say(&format!(
                    "You can see this set and pull others' changes: they keep coming in. Your own changes are kept \
                     on this computer, but don't upload until {owner} invites you (GitHub ▸ Invite People… on \
                     their side). Once you've accepted the invitation, they upload on the next sync."
                )),
                cx,
            ))
            .child(
                row()
                    .when_some(slug, |el, (owner, name)| {
                        el.child(
                            Button::new("github-read-only-page")
                                .label("Open on GitHub")
                                .outline()
                                .small()
                                .on_click(move |_, _, cx| cx.open_url(&format!("https://github.com/{owner}/{name}"))),
                        )
                    })
                    .child(
                        Button::new("github-read-only-check")
                            .label("Check Again")
                            .primary()
                            .small()
                            .disabled(busy)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::CheckAccess))),
                    ),
            )
            .into_any_element()
    }
}

impl Render for GithubDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let body = match self.mode {
            _ if let Some(cloning) = &self.cloning => self.render_cloning(cloning, cx),
            // Before signing in, and before anything goes to GitHub.
            _ if self.needs_git()
                && let Some(git) = crate::git_notice::no_sharing(cx) =>
            {
                crate::git_notice::help("github-git", git, cx).into_any_element()
            }
            Mode::SignIn => self.render_sign_in(cx),
            Mode::Share => self.render_share(cx),
            Mode::Open => self.render_open(cx),
            Mode::Invite => self.render_invite(cx),
            Mode::StopSharing => self.render_stop_sharing(cx),
            Mode::ReadOnly => self.render_read_only(cx),
            Mode::Unfinished(op) => self.render_unfinished(op, cx),
        };
        div()
            .id("github-dialog")
            .key_context("GithubDialog")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::on_key))
            .w(px(600.))
            .max_h(px(560.))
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
                row()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(div().text_color(colors.text_muted).child("☁"))
                    .child(
                        div().flex_1().text_color(colors.text).font_weight(FontWeight::SEMIBOLD).child(self.title(cx)),
                    )
                    .child(
                        Button::new("github-dialog-close")
                            .label("×")
                            .ghost()
                            .xsmall()
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Dismiss))),
                    ),
            )
            .child(div().id("github-dialog-body").flex_1().min_h_0().overflow_y_scroll().px_4().py_3().child(body))
            // A download shows its own step.
            .when(
                self.cloning.is_none() && (self.busy.is_some() || self.error.is_some() || self.info.is_some()),
                |el| {
                    el.child(
                        div()
                            .px_4()
                            .py_2()
                            .border_t_1()
                            .border_color(colors.border_variant)
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .when_some(self.busy.clone(), |el, busy| {
                                el.child(div().text_color(colors.text_muted).child(busy))
                            })
                            .when_some(self.error.clone(), |el, error| {
                                el.child(div().text_color(colors.error).child(error))
                            })
                            .when_some(self.info.clone(), |el, info| el.child(div().text_color(rgb(OK)).child(info))),
                    )
                },
            )
    }
}
