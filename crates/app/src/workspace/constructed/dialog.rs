//! New Deck Collection… and Edit Format's Sets…: picking the sets the decks
//! of a collection may use, the person's own and Magic's, in the one dialog
//! that lists sets ([`crate::magic_set::dialog`]). A new collection's name is
//! offered there after its sets ("SWE + NOR", with a number when another has
//! it), to type over. It is made at once; the Magic sets among its sets that
//! aren't here come after, listed meanwhile as not downloaded.

use anyhow::Context as _;

use super::*;
use crate::magic_set::dialog::{Chosen, Yours};

impl Workspace {
    /// New Deck Collection…: asks for its sets and its name.
    pub(in crate::workspace) fn ask_new_collection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_set_picker(None, Vec::new(), window, cx);
    }

    /// Edit Format's Sets…: the collection's, to change.
    pub(in crate::workspace) fn ask_format_sets(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        let codes = self.collection(folder).map(|collection| collection.format.sets.clone()).unwrap_or_default();
        self.show_set_picker(Some(folder.to_owned()), codes, window, cx);
    }

    /// The sets to pick from: those on this computer, and those the collection
    /// `folder` lists that aren't.
    pub(in crate::workspace) fn sets_to_pick(&self, folder: Option<&str>) -> Vec<Yours> {
        let Some(constructed) = &self.constructed else { return Vec::new() };
        let mut yours: Vec<Yours> = constructed
            .sets
            .list()
            .iter()
            .filter(|set| !set.is_missing())
            .map(|set| {
                let meta = card::project::load_set(&set.path).unwrap_or_default();
                Yours {
                    code: set.code.clone(),
                    name: if set.name.trim().is_empty() { set.code.clone() } else { set.name.clone() },
                    cards: card::project::card_files(&set.path).len(),
                    scryfall: card::magic_set::scryfall_code(&meta).map(str::to_owned),
                    there: true,
                }
            })
            .collect();
        if let Some(collection) = folder.and_then(|folder| self.collection(folder)) {
            for code in &collection.format.sets {
                if !yours.iter().any(|set| set.code == *code) {
                    yours.insert(
                        0,
                        Yours {
                            code: code.clone(),
                            name: collection.format.set_name(code).unwrap_or(code).to_owned(),
                            cards: 0,
                            scryfall: collection.format.magic_set(code).map(str::to_owned),
                            there: false,
                        },
                    );
                }
            }
        }
        yours
    }

    /// The picker's Create or Save: the collection has the sets chosen at once,
    /// those to come by the codes they will have.
    pub(in crate::workspace) fn sets_chosen(
        &mut self,
        chosen: &Chosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let library = self.library().cloned().context("There is no Play library.")?;
        let mut codes = chosen.sets.clone();
        let mut coming = Vec::new();
        let own = self.own_sets();
        for (scryfall, code, name) in &chosen.magic {
            // One that is here after all: no download.
            let code = match crate::magic_set::here(&own, scryfall) {
                Some(set) => library.know_set(&set.path, &set.name, &set.code)?,
                None => {
                    coming.push((code.clone(), scryfall.clone(), name.clone()));
                    code.clone()
                }
            };
            if !codes.contains(&code) {
                codes.push(code);
            }
        }
        let apply = |format: &mut card::play::Format| {
            format.official = chosen.official.clone();
            for (code, scryfall, name) in &coming {
                format.expect_magic_set(code, scryfall, name);
            }
        };
        if let Some(folder) = &chosen.editing {
            self.save_collection(folder, cx);
            let collection = library.edit_format(folder, &codes, apply)?;
            self.collection_written(folder, &collection.folder, window, cx);
        } else {
            let mut format = card::play::Format::of(&codes);
            apply(&mut format);
            self.create_collection(format, chosen.name.as_deref(), window, cx)?;
        }
        if !coming.is_empty() && !chosen.download_later {
            let coming = coming.into_iter().map(|(code, scryfall, name)| (scryfall, code, name)).collect();
            self.download_magic_sets(coming, window, cx);
        }
        Ok(())
    }
}
