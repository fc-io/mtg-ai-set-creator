//! GitHub in the app (`docs/github.md`): the account ([`account`]), the
//! dialogs to sign in, share, open and invite ([`dialog`]), the Resolve
//! changes page ([`resolve`]) and the AI merge ([`ai_merge`]). Git,
//! syncing, merging and the API are the `sync` crate's; the workspace runs
//! syncs and draws the status bar's cloud (`workspace/github.rs`).

pub mod account;
pub mod ai_merge;
pub mod dialog;
pub mod resolve;

/// How often a shared set syncs by itself, edits or not (to bring in
/// others' changes).
pub const POLL: std::time::Duration = std::time::Duration::from_secs(5 * 60);
