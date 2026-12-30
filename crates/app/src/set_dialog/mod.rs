//! The dialog for a new set over the window (`docs/features.md`, "Sets"):
//! **New Set…**, **New Set from Sample…** and **Duplicate Set…**. Each asks
//! for the set's name and puts it in the sets folder (`~/Documents/MTG
//! Sets`, [`crate::project::sets_dir`]), in a folder named after it ("Draft
//! Night 2" when "Draft Night" is taken; [`card::duplicate::folder_for`]),
//! shown as text: there's no folder to pick. Duplicate Set… also takes a
//! code, and can share the copy on GitHub as a new repository and invite
//! people (prefilled with who has the original). The workspace does the
//! work (`workspace/new_set.rs`, `workspace/duplicate_set.rs`) and carries
//! out what it emits ([`SetDialogEvent`]); [`render`] draws it.

mod render;

use std::path::{Path, PathBuf};

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use crate::github::account;

/// What the dialog makes.
#[derive(Clone, Debug)]
pub enum Kind {
    New,
    FromSample,
    /// A copy of the open set.
    Duplicate(Original),
}

/// The set Duplicate Set… copies.
#[derive(Clone, Debug, Default)]
pub struct Original {
    pub name: String,
    pub code: String,
    /// Magic copies are independent, not another installation of the original.
    pub magic: bool,
    /// Its GitHub repository (`owner/name`), if it's shared.
    pub repo: Option<(String, String)>,
}

/// What Create asks for.
#[derive(Clone, Debug)]
pub struct Request {
    pub name: String,
    /// Duplicate Set…'s code; a new set's comes from its name.
    pub code: Option<String>,
    /// The set's folder, not there yet.
    pub dir: PathBuf,
    /// Share it on GitHub as a new private repository.
    pub share: bool,
    /// GitHub usernames to invite once it's shared.
    pub invites: Vec<String>,
}

pub enum SetDialogEvent {
    Create(Request),
    Dismiss,
}

pub struct SetDialog {
    kind: Kind,
    /// The sets folder.
    parent: PathBuf,
    name_input: Entity<InputState>,
    code_input: Entity<InputState>,
    share: bool,
    invite_input: Entity<InputState>,
    invites: Vec<String>,
    /// What is under way ("Copying the set…").
    busy: Option<SharedString>,
    error: Option<SharedString>,
    /// The set was made, but some invitations failed: one line each.
    report: Option<Vec<String>>,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SetDialogEvent> for SetDialog {}

impl Focusable for SetDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.name_input.focus_handle(cx)
    }
}

impl SetDialog {
    pub fn new(kind: Kind, parent: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = |placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let name_input = input("Set name", window, cx);
        let code_input = input("Code", window, cx);
        let invite_input = input("GitHub username", window, cx);
        let (name, code) = match &kind {
            Kind::Duplicate(original) => (format!("{} copy", original.name), original.code.clone()),
            Kind::New | Kind::FromSample => ("My Set".to_string(), String::new()),
        };
        name_input.update(cx, |input, cx| input.set_value(name, window, cx));
        code_input.update(cx, |input, cx| input.set_value(code, window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&name_input, window, |this, _, event: &InputEvent, _, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => this.create(cx),
                _ => {}
            }),
            cx.subscribe_in(&code_input, window, |this, _, event: &InputEvent, _, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.create(cx)
                }
            }),
            cx.subscribe_in(&invite_input, window, |this, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.add_invite(window, cx)
                }
            }),
        ];
        let signed_in = account::get(cx).signed_in;
        let share = signed_in && matches!(&kind, Kind::Duplicate(Original { repo: Some(_), .. }));
        let mut dialog = Self {
            kind,
            parent,
            name_input,
            code_input,
            share,
            invite_input,
            invites: Vec::new(),
            busy: None,
            error: None,
            report: None,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        dialog.load_people(cx);
        dialog
    }

    fn title(&self) -> &'static str {
        match self.kind {
            Kind::New => "New Set",
            Kind::FromSample => "New Set from Sample",
            Kind::Duplicate(_) => "Duplicate Set",
        }
    }

    fn name(&self, cx: &App) -> String {
        self.name_input.read(cx).value().trim().to_string()
    }

    /// Where the set goes, as its name is now.
    pub fn target(&self, cx: &App) -> PathBuf {
        card::duplicate::folder_for(&self.parent, &self.name(cx))
    }

    /// Prefills the invitations with who has the original's repository
    /// (collaborators and pending invitations, the account itself left
    /// out); quiet if GitHub won't say (only the owner may ask).
    fn load_people(&mut self, cx: &mut Context<Self>) {
        let Kind::Duplicate(Original { repo: Some((owner, name)), .. }) = &self.kind else { return };
        let Some(token) = account::token() else { return };
        let me = account::get(cx).user.map(|user| user.login).unwrap_or_default();
        let (owner, name) = (owner.clone(), name.clone());
        let task = cx.background_spawn(async move {
            let (people, pending) = sync::github::people(&token, &owner, &name);
            let mut people = people.unwrap_or_default();
            people.extend(pending.unwrap_or_default().into_iter().map(|invitation| invitation.login));
            people.retain(|login| !login.eq_ignore_ascii_case(&me));
            people
        });
        cx.spawn(async move |this, cx| {
            let people = task.await;
            this.update(cx, |this, cx| {
                for login in people {
                    this.push_invite(login);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn push_invite(&mut self, login: String) {
        if !login.is_empty() && !self.invites.iter().any(|have| have.eq_ignore_ascii_case(&login)) {
            self.invites.push(login);
        }
    }

    fn add_invite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = sync::github::typed_login(&self.invite_input.read(cx).value());
        if typed.is_empty() {
            return;
        }
        self.push_invite(typed);
        self.invite_input.update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn remove_invite(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix < self.invites.len() {
            self.invites.remove(ix);
            cx.notify();
        }
    }

    fn create(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() || self.report.is_some() {
            return;
        }
        let name = self.name(cx);
        if name.is_empty() {
            self.error = Some("Give the set a name".into());
            cx.notify();
            return;
        }
        let code = match self.kind {
            Kind::Duplicate(_) => {
                let code = self.code_input.read(cx).value().trim().to_uppercase();
                if code.is_empty() {
                    self.error = Some("Give the set a code (three letters, as DRN)".into());
                    cx.notify();
                    return;
                }
                Some(code)
            }
            Kind::New | Kind::FromSample => None,
        };
        let sharing = self.sharing(cx);
        let invites = if sharing { self.invites.clone() } else { Vec::new() };
        self.error = None;
        let request = Request { dir: self.target(cx), name, code, share: sharing, invites };
        cx.emit(SetDialogEvent::Create(request));
    }

    /// Whether Create shares the copy: asked for, and signed in.
    fn sharing(&self, cx: &App) -> bool {
        self.share && account::get(cx).signed_in && matches!(self.kind, Kind::Duplicate(Original { magic: false, .. }))
    }

    /// The workspace is making the set.
    pub fn working(&mut self, what: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.busy = Some(what.into());
        self.error = None;
        cx.notify();
    }

    pub fn failed(&mut self, error: String, cx: &mut Context<Self>) {
        self.busy = None;
        self.error = Some(error.into());
        cx.notify();
    }

    /// Made and opened, but these invitations failed.
    pub fn invites_failed(&mut self, lines: Vec<String>, cx: &mut Context<Self>) {
        self.busy = None;
        self.report = Some(lines);
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            cx.stop_propagation();
            cx.emit(SetDialogEvent::Dismiss);
        }
    }
}

/// `path` with the home folder as `~`, as the dialog and the set switcher
/// show it.
pub fn tilde(path: &Path) -> String {
    tilde_in(path, dirs::home_dir().as_deref())
}

/// [`tilde`] with `home` as the home folder: only whole folder names
/// count, so `/Users/annabel` isn't `~bel` in `/Users/anna`.
fn tilde_in(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) => format!("~/{}", card::paths::slashed(rest)),
        None => path.display().to_string(), // slash-ok: a real path, shown as is
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::tilde_in;

    #[test]
    fn the_home_folder_shows_as_a_tilde() {
        let home = Path::new("/Users/anna");
        assert_eq!(tilde_in(Path::new("/Users/anna/Sets/Bjära"), Some(home)), "~/Sets/Bjära");
        assert_eq!(tilde_in(Path::new("/Users/annabel/Set"), Some(home)), "/Users/annabel/Set");
        assert_eq!(tilde_in(Path::new("/Volumes/Set"), Some(home)), "/Volumes/Set");
        assert_eq!(tilde_in(Path::new("/Volumes/Set"), None), "/Volumes/Set");
    }
}
