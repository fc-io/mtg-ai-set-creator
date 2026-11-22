//! Sharing a set on GitHub, with no GPUI: the set's git repository
//! ([`git`], [`setup`]), syncing it ([`engine`]), merging card files field
//! by field ([`merge`]), the conflicts a person settles ([`conflict`]),
//! asking the AI to merge a file ([`ai`]) and the GitHub API ([`github`]).
//! The app's side (sign-in, dialogs, the Resolve page, the status bar) is
//! `crates/app/src/github`. Design and use: `docs/github.md`.

pub mod ai;
pub mod conflict;
pub mod engine;
pub mod git;
pub mod github;
pub mod merge;
pub mod setup;
