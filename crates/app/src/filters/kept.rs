//! Where the filter of a Pick order is remembered: Limited's own folder in
//! the Play library (`.mtg/limited/pick-order.toml`, a table per set by its
//! code). It is this computer's, as the tabs are: never in the set, whose
//! `[filter]` is its editor's.

use std::path::{Path, PathBuf};

use card::filter::CardFilter;

const FILE: &str = "pick-order.toml";

#[derive(Clone, Debug)]
pub struct Kept {
    file: PathBuf,
    /// The set's code.
    set: String,
}

impl Kept {
    /// The filter of the set `set`'s Pick order, in Limited's folder `dir`.
    pub fn new(dir: &Path, set: String) -> Self {
        Self { file: dir.join(FILE), set }
    }

    /// Every set's; none from a file that doesn't read, which only holds
    /// filters.
    fn all(&self) -> toml::Table {
        std::fs::read_to_string(&self.file).ok().and_then(|text| text.parse().ok()).unwrap_or_default()
    }

    pub(super) fn load(&self) -> CardFilter {
        self.all().remove(&self.set).and_then(|filter| filter.try_into().ok()).unwrap_or_default()
    }

    pub(super) fn save(&self, filter: &CardFilter) {
        let mut all = self.all();
        match toml::Value::try_from(filter) {
            Ok(_) if *filter == CardFilter::default() => drop(all.remove(&self.set)),
            Ok(filter) => drop(all.insert(self.set.clone(), filter)),
            Err(err) => return eprintln!("couldn't keep the Pick order's filter: {err}"),
        }
        if let Err(err) = card::project::atomic_write(&self.file, &all.to_string()) {
            // slash-ok: a real file, in the log.
            eprintln!("couldn't write {}: {err}", self.file.display());
        }
    }
}
