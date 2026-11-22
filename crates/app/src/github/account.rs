//! The GitHub account: its token in the Keychain
//! ([`Secret::GitHub`](crate::settings::secrets::Secret::GitHub), or
//! `MTG_GITHUB_TOKEN`), and who it is (looked up once, kept in a global so
//! the Settings tab, the dialogs and commits can use the name).

use gpui_kit::*;
use sync::github::{self, User};
use sync::setup::Identity;

use crate::settings::secrets::{self, Secret};

/// Who is signed in, once known.
#[derive(Clone, Debug, Default)]
pub struct Account {
    pub user: Option<User>,
    /// Looking it up failed (the token was revoked, or offline).
    pub error: Option<String>,
    /// Whether there is a token at all.
    pub signed_in: bool,
}

impl Global for Account {}

impl Account {
    /// The name and email commits carry.
    pub fn identity(&self) -> Option<Identity> {
        let user = self.user.as_ref()?;
        Some(Identity::github(&user.login, user.id, user.name.as_deref()))
    }

    /// "fclawbot (Fredrik)" or "signed in".
    pub fn label(&self) -> String {
        match &self.user {
            Some(User { login, name: Some(name), .. }) if name != login => format!("{login} ({name})"),
            Some(user) => user.login.clone(),
            None => "signed in".into(),
        }
    }
}

/// The token, if signed in.
pub fn token() -> Option<String> {
    secrets::lookup(Secret::GitHub).map(|(token, _)| token)
}

/// The OAuth App's client ID ("Sign in with GitHub"), if one is set.
pub fn client_id() -> Option<String> {
    crate::settings::get_opt(crate::settings::Key::GitHubClientId)
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
}

pub fn get(cx: &App) -> Account {
    cx.try_global::<Account>().cloned().unwrap_or_default()
}

/// Looks up who the token belongs to, in the background, into the global.
pub fn refresh(cx: &mut App) {
    let task = cx.background_spawn(async move {
        let token = token();
        let user = token.as_deref().map(github::user);
        (token.is_some(), user)
    });
    cx.spawn(async move |cx| {
        let (signed_in, user) = task.await;
        cx.update(|cx| {
            let account = match user {
                Some(Ok(user)) => Account { user: Some(user), error: None, signed_in },
                Some(Err(err)) => Account { user: None, error: Some(format!("{err:#}")), signed_in },
                None => Account::default(),
            };
            cx.set_global(account);
            cx.refresh_windows();
        });
    })
    .detach();
}

/// Stores `token` (checked first: it must name an account) and makes it
/// the account. Runs on a background thread.
pub fn store_token(token: &str) -> anyhow::Result<User> {
    let token = token.trim();
    let user = github::user(token)?;
    secrets::set(Secret::GitHub, Some(token))?;
    Ok(user)
}

/// Signs out: the token leaves the Keychain.
pub fn sign_out(cx: &mut App) {
    if let Err(err) = secrets::set(Secret::GitHub, None) {
        eprintln!("mtg-ai-set-creator: couldn't remove the GitHub token: {err:#}");
    }
    cx.set_global(Account::default());
    cx.refresh_windows();
}

/// Records a freshly signed-in user.
pub fn signed_in(user: User, cx: &mut App) {
    cx.set_global(Account { user: Some(user), error: None, signed_in: true });
    cx.refresh_windows();
}
