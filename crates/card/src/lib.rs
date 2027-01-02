//! The card and set model, with no GPUI: a card ([`Card`], one
//! `card/*.toml` file), its mana symbols ([`mana`]), the set project
//! folder ([`project`]), a set's numbers ([`stats`]), targets
//! ([`targets`]) and their presets ([`presets`]), collector numbers
//! ([`numbering`]), placeholder art
//! ([`art`]), print runs ([`print_run`]), matching art to
//! cards by name ([`art_match`]), versions of a card's art
//! ([`art_versions`]), per-card template part overrides
//! ([`card_parts`]), keeping cards right when such files go
//! ([`deleted`]) and following files as they change ([`watch`]).
//!
//! The file format is documented in `docs/card-format.md`.

pub mod app_dir;
pub mod archive;
pub mod archive_fixups;
pub mod art;
pub mod art_match;
pub mod art_missing;
pub mod art_prompts;
pub mod art_styles;
pub mod art_versions;
pub mod attribution;
mod card;
pub mod card_bundle;
mod card_colors;
pub mod card_ids;
pub mod card_map;
pub mod card_parts;
pub mod card_types;
pub mod checks;
pub mod cockatrice;
pub mod cockatrice_ids;
pub mod compare;
pub mod completion;
pub mod deck_columns;
pub mod deck_free;
pub mod deck_list;
pub mod deck_piles;
pub mod deck_rows;
pub mod decks;
pub mod deleted;
pub mod design;
pub mod diff;
pub mod draft;
pub mod duplicate;
pub mod face_edit;
pub mod faces;
pub mod fields;
pub mod filter;
pub mod filter_index;
/// A synthetic library as big as a Legacy format, for tests and timings.
#[cfg(any(test, feature = "test-writes"))]
pub mod fixtures;
pub mod flag_notes;
pub mod flags;
pub mod fold;
pub mod folders;
pub mod frame_color;
pub mod fresh;
pub mod frozen;
pub mod game;
pub mod git;
pub mod git_check;
pub mod git_safety;
pub mod git_status;
pub mod goals;
pub mod history;
pub mod image_file;
pub mod keywords;
pub mod lang;
pub mod leveler;
pub mod links;
pub mod lint;
pub mod lore;
pub mod magic_set;
pub mod mana;
pub mod markdown;
pub mod missing;
pub mod moves;
pub mod news;
pub mod numbering;
pub mod odds;
pub mod paths;
pub mod platform;
pub mod play;
pub mod presets;
pub mod print_run;
pub mod project;
pub mod reference;
pub mod rename;
pub mod reviews;
pub mod roles;
pub mod rules_markup;
pub mod rules_text;
pub mod set_edit;
pub mod set_facts;
pub mod set_lock;
pub mod set_map;
pub mod set_symbol;
pub mod stats;
pub mod steps;
pub mod targets;
pub mod targets_edit;
pub mod texture;
pub mod type_skeleton;
pub mod watch;

pub use card::{Border, Card, Frame, FrameEffect, Rarity, pt_text};
pub use card_map::CardMap;
pub use faces::{CardLayout, Face, MeldHalf, SplitKind};
pub use project::SetMeta;

#[cfg(test)]
mod subfolders_tests;
