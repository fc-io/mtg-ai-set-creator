//! What Constructed (`workspace/constructed/`) shows in its tabs beside a
//! deck's preview (`crate::deck_view`): a collection's card overview
//! ([`overview`]) and the Preview of its `format.toml` ([`format_page`]).
//! Everything around them is the editor's workspace.

mod collection_page;
pub(crate) mod deck_menu;
mod format_page;
mod overview;

pub(crate) use collection_page::{CollectionPage, RenameTo};
#[cfg(test)]
pub(crate) use deck_menu::menu_rows;
pub(crate) use format_page::{FormatPage, FormatPageEvent};
pub(crate) use overview::{FormatCards, OverviewEvent};
