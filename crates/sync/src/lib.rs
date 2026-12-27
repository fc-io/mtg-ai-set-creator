//! Sharing a set, or a constructed format ([`kind`]), on GitHub, with no
//! GPUI: the set's git repository
//! ([`git`], [`setup`]; cloning one with progress, [`clone`] and
//! [`progress`]), syncing it ([`engine`]) without ever taking the app's
//! own `.mtg/` from GitHub ([`app_dir`]), merging card files field
//! by field ([`merge`]), the conflicts a person settles ([`conflict`]),
//! settling them all at once as a last resort ([`force`]),
//! asking the AI to merge a file ([`ai`]), the GitHub API ([`github`]), the
//! shared set's README ([`readme`]) and the downloadable sample set
//! ([`sample`]).
//! The app's side (sign-in, dialogs, the Resolve page, the status bar) is
//! `crates/app/src/github`. Design and use: `docs/github.md`.

pub mod ai;
pub mod app_dir;
pub mod clone;
pub mod conflict;
pub mod engine;
pub mod force;
pub mod git;
pub mod github;
mod held;
pub mod kind;
pub mod link_folders;
mod links;
pub mod merge;
pub mod progress;
pub mod readme;
mod remote;
pub mod sample;
pub mod setup;
pub mod unfinished;
