//! The card and set model, with no GPUI: a card ([`Card`], one
//! `cards/*.toml` file), its mana symbols ([`mana`]), the set project
//! folder ([`project`]), a set's numbers ([`stats`]) and placeholder art
//! ([`art`]).
//!
//! The file format is documented in `docs/card-format.md`.

pub mod art;
pub mod cockatrice;
mod card;
pub mod mana;
pub mod project;
pub mod stats;
pub mod texture;

pub use card::{Border, Card, Frame, Rarity};
pub use project::SetMeta;
