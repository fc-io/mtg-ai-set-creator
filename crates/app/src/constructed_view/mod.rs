//! What Constructed (`workspace/constructed/`) shows in its tabs beside a
//! deck's preview (`crate::deck_view`): a format's card overview
//! ([`overview`]) and the Preview of its `format.toml` ([`format_page`]).
//! Everything around them is the editor's workspace.

mod format_page;
mod overview;

pub(crate) use format_page::{FormatPage, FormatPageEvent, set_toggle};
pub(crate) use overview::{FormatCards, OverviewEvent};
