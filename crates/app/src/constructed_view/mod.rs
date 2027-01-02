//! What Constructed (`workspace/constructed/`) shows in its tabs beside a
//! deck's preview (`crate::deck_view`): a collection's card overview
//! ([`overview`]), its table of decks ([`decks_overview`]) and the Preview of its `format.toml` ([`format_page`]).
//! Everything around them is the editor's workspace.

mod collection_cards;
mod collection_filter;
mod collection_page;
pub(crate) mod deck_menu;
mod decks_overview;
mod format_page;
mod overview;

pub(crate) use collection_cards::CollectionCards;
#[cfg(test)]
pub(crate) use collection_filter::TYPING;
pub(crate) use collection_page::{CollectionPage, RenameTo, ShowOverview};
#[cfg(test)]
pub(crate) use deck_menu::menu_rows;
pub(crate) use decks_overview::{DecksOverview, OpenDeck, TAB_FILE as DECKS_TAB_FILE};
pub(crate) use format_page::{FormatPage, FormatPageEvent};
pub(crate) use overview::{FormatCards, OverviewEvent};
