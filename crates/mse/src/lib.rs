//! Magic Set Editor sets (`.mse-set`) in and out, with no GPUI
//! (`docs/mse.md`). A `.mse-set` is a zip of a `set` file in MSE's
//! indented `key: value` format ([`tree`]) and the card images
//! ([`package`]). [`import`] reads its cards into a set folder (card
//! files, art in `card art/`), [`export`] writes a set as one. Mana costs
//! ([`mana`]), tagged rules text ([`tags`]) and frame colours ([`frame`])
//! convert both ways; the fields in between are [`fields`].

pub mod export;
pub mod fields;
pub mod frame;
pub mod import;
pub mod keywords;
pub mod mana;
pub mod package;
pub mod symbol;
pub mod tags;
pub mod tree;
mod write;

pub use export::{DEFAULT_STYLESHEET, ExportOptions, ExportReport, default_stylesheet, export};
pub use package::Package;
pub use write::{Conflict, ImportOptions, ImportReport, Warning, import, import_package};

/// The extension of MSE's set files.
pub const EXTENSION: &str = "mse-set";
