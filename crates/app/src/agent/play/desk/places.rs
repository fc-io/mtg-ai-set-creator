//! Decks and folders of them moved, copied and made, on the desk
//! ([`super`]): each a step of its own after the answer's other changes, in
//! the answer's order (`card::play::Library::transfer` makes them). The
//! desk follows where everything is, so a later action finds it there; a
//! change names it as it was before the answer (`card::play::Names`).

use anyhow::{Context as _, bail, ensure};
use card::decks::{base_of, dir_of, in_dir};
use card::play::{How, PlayChange, deck_key, is_folder_name, is_in, rekey, split_key};
use serde_json::Value;

use super::{DeckFile, Desk, change, collection_named, text_of};
use crate::agent::play::{PLACE, PlayEdit};
use crate::agent::review::FieldChange;

/// A folder of decks.
#[derive(Clone, Debug)]
pub(super) struct Dir {
    /// Its key as a change names it: from before the answer, or planned.
    pub(super) name: String,
    /// Its key as the answer leaves it.
    pub(super) now: String,
}

/// Whether both are the same but for case.
fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl Desk<'_> {
    /// A step of its own, for the list of changes.
    pub(in crate::agent::play) fn step(
        &mut self,
        change: PlayChange,
        title: &str,
        file: String,
        changes: Vec<FieldChange>,
    ) {
        self.steps.push(PlayEdit { change, title: title.to_owned(), file, changes, refused: Vec::new() });
    }

    /// The folder of the collection in `folder` called `asked`, by its path
    /// (`Aggro/Red`), or by its name alone when only one is.
    pub(super) fn dir_called(&self, folder: &str, asked: &str) -> anyhow::Result<Option<Dir>> {
        let own = |dir: &&Dir| split_key(&dir.now).is_some_and(|(collection, _)| collection == folder);
        let path = |dir: &Dir| split_key(&dir.now).map_or("", |(_, path)| path).to_owned();
        let own: Vec<&Dir> = self.dirs.iter().filter(own).collect();
        if let Some(there) = own.iter().find(|dir| same(&path(dir), asked)) {
            return Ok(Some((*there).clone()));
        }
        let named: Vec<&&Dir> = own.iter().filter(|dir| same(base_of(&path(dir)), asked)).collect();
        match named.as_slice() {
            [] => Ok(None),
            [one] => Ok(Some((**one).clone())),
            several => {
                let paths: Vec<String> = several.iter().map(|dir| path(dir)).collect();
                bail!("several folders are called {asked}: say which ({})", paths.join(", "))
            }
        }
    }

    /// The folder `asked` of the collection in `folder` (its `decks/` for
    /// none), made with those it is in when it isn't there.
    pub(super) fn dir_or_new(&mut self, folder: &str, asked: Option<&str>) -> anyhow::Result<Dir> {
        let top = deck_key(folder, "");
        let asked = asked.map(|asked| asked.trim().trim_matches('/')).filter(|asked| !asked.is_empty());
        let Some(asked) = asked.filter(|asked| !same(asked, card::decks::DIR)) else {
            return Ok(Dir { name: top.clone(), now: top });
        };
        if let Some(there) = self.dir_called(folder, asked)? {
            return Ok(there);
        }
        let mut parent = Dir { name: top.clone(), now: top };
        ensure!(
            asked.trim_start_matches("./").split('/').all(is_folder_name) && !asked.starts_with("collections/"),
            "{} can't be a folder of decks (a name, or names with / between them)",
            asked.trim_start_matches("./")
        );
        for part in asked.split('/').filter(|part| *part != ".") {
            let inside = |dir: &str| if dir.ends_with('/') { format!("{dir}{part}") } else { format!("{dir}/{part}") };
            let (name, now) = (inside(&parent.name), inside(&parent.now));
            if let Some(there) = self.dirs.iter().find(|dir| same(&dir.now, &now)) {
                parent = there.clone();
                continue;
            }
            // One name for one folder within an answer.
            ensure!(
                !self.dirs.iter().any(|dir| same(&dir.name, &name)),
                "the answer moved another folder called {part} from there: make this one in an answer of its own"
            );
            let shown = split_key(&now).map_or("", |(_, dir)| dir).to_owned();
            let line = change(PLACE, None, Some(self.context.place_name(&deck_key(folder, ""))));
            self.step(PlayChange::NewFolder { key: name.clone() }, &shown, String::new(), vec![line]);
            parent = Dir { name, now };
            self.dirs.push(parent.clone());
        }
        Ok(parent)
    }

    /// Where a `move_…` or `copy_…` goes: its `to_collection` (left out, the
    /// one it is in) and `to_folder`.
    fn goal(&mut self, home: &str, action: &Value) -> anyhow::Result<Dir> {
        let folder = match text_of(action, "to_collection") {
            Some(name) => {
                let at = self.collection(Some(name))?;
                self.collections[at].folder.clone()
            }
            None => home.to_owned(),
        };
        ensure!(
            ["to_collection", "to_folder"].iter().any(|key| action.get(key).is_some_and(|to| !to.is_null())),
            "no collection or folder given to put it in"
        );
        self.dir_or_new(&folder, action.get("to_folder").and_then(Value::as_str))
    }

    pub(super) fn transfer_deck(&mut self, moves: bool, action: &Value) -> anyhow::Result<()> {
        let at = self.deck(action)?;
        let into = self.goal(&self.decks[at].folder.clone(), action)?;
        let (folder, dir) = split_key(&into.now).map(|(a, b)| (a.to_owned(), b.to_owned())).unwrap_or_default();
        let draft = &self.decks[at];
        let (name, here) = (draft.name().to_owned(), draft.folder == folder && draft.dir == dir);
        let place = self.context.place_name(&into.now);
        if moves && here {
            self.said.push(format!("{name} is in {place} already."));
            return Ok(());
        }
        if draft.before.is_none() {
            // Not there yet: made where it goes.
            if moves {
                let draft = &mut self.decks[at];
                (draft.folder, draft.dir) = (folder, dir);
            } else {
                let deck: DeckFile = draft.deck.clone();
                let copy = if here { format!("{name} 2") } else { name };
                self.new_deck(folder, dir, &copy, deck);
            }
            return Ok(());
        }
        let was = self.context.place_name(&deck_key(&draft.folder, &draft.dir));
        let key = draft.key.clone();
        let stem = base_of(split_key(&key).map_or("", |(_, stem)| stem)).to_owned();
        let how = if moves { How::Move } else { How::Copy };
        let file = card::play::deck_rel(&deck_key(&folder, &in_dir(&dir, &stem)));
        let line = change(PLACE, Some(was), Some(place));
        self.step(PlayChange::Transfer { key, is_dir: false, into: into.name, how }, &name, file, vec![line]);
        if moves {
            let draft = &mut self.decks[at];
            (draft.folder, draft.dir) = (folder, dir);
        }
        Ok(())
    }

    /// The folder an action's `folder` names, in its `collection`.
    pub(super) fn dir_named(&self, action: &Value) -> anyhow::Result<Dir> {
        let asked = text_of(action, "folder").context("no folder given")?.trim_matches('/');
        let at = self.collection(collection_named(action))?;
        let folder = &self.collections[at].folder;
        self.dir_called(folder, asked)?.with_context(|| {
            let own = self.dirs.iter().filter_map(|dir| split_key(&dir.now));
            let own: Vec<&str> = own.filter(|(collection, _)| collection == folder).map(|(_, dir)| dir).collect();
            format!(
                "there is no folder {asked} in {} (there are: {})",
                self.collections[at].collection.name,
                super::list(&own)
            )
        })
    }

    pub(super) fn transfer_folder(&mut self, moves: bool, action: &Value) -> anyhow::Result<()> {
        let dir = self.dir_named(action)?;
        let (home, path) = split_key(&dir.now).map(|(a, b)| (a.to_owned(), b.to_owned())).unwrap_or_default();
        let into = self.goal(&home, action)?;
        ensure!(into.now != dir.now && !is_in(&into.now, &dir.now), "the folder {path} can't go into itself");
        let place = self.context.place_name(&into.now);
        let was = deck_key(&home, dir_of(&path));
        if moves && was == into.now {
            self.said.push(format!("The folder {path} is in {place} already."));
            return Ok(());
        }
        let how = if moves { How::Move } else { How::Copy };
        let line = change(PLACE, Some(self.context.place_name(&was)), Some(place));
        let step = PlayChange::Transfer { key: dir.name.clone(), is_dir: true, into: into.name, how };
        self.step(step, &path, String::new(), vec![line]);
        if moves {
            let (there, inside) = split_key(&into.now).unwrap_or_default();
            self.dir_moved(&dir.now, &deck_key(there, &in_dir(inside, base_of(&path))));
        }
        Ok(())
    }

    /// The folder at `from` is at `to`: what is in it follows.
    pub(super) fn dir_moved(&mut self, from: &str, to: &str) {
        for dir in &mut self.dirs {
            dir.now = rekey(&dir.now, from, to);
        }
        for draft in &mut self.decks {
            let now = rekey(&deck_key(&draft.folder, &draft.dir), from, to);
            if let Some((folder, dir)) = split_key(&now) {
                (draft.folder, draft.dir) = (folder.to_owned(), dir.to_owned());
            }
        }
    }

    pub(super) fn create_folder(&mut self, action: &Value) -> anyhow::Result<()> {
        let asked = text_of(action, "folder").or_else(|| text_of(action, "name")).context("the folder has no name")?;
        let asked = asked.trim_matches('/').to_owned();
        let at = self.collection(collection_named(action))?;
        let (folder, name) = (self.collections[at].folder.clone(), self.collections[at].collection.name.clone());
        if self.dirs.iter().any(|dir| same(&dir.now, &deck_key(&folder, &asked))) {
            self.said.push(format!("{name} has a folder {asked} already."));
            return Ok(());
        }
        // By its path: a folder of that name in another folder is another one.
        let path = if asked.contains('/') { asked } else { format!("./{asked}") };
        self.dir_or_new(&folder, Some(&path)).map(drop)
    }

    pub(super) fn rename_folder(&mut self, action: &Value) -> anyhow::Result<()> {
        let dir = self.dir_named(action)?;
        let name = text_of(action, "name").context("no new name given")?;
        let (folder, path) = split_key(&dir.now).map(|(a, b)| (a.to_owned(), b.to_owned())).unwrap_or_default();
        // Given with the folder it is in, which stays.
        let name = name.rsplit_once('/').filter(|(parent, _)| same(parent, dir_of(&path))).map_or(name, |(_, own)| own);
        ensure!(is_folder_name(name), "{name} can't be a folder's name");
        let to = deck_key(&folder, &in_dir(dir_of(&path), name));
        if to == dir.now {
            self.said.push(format!("The folder {path} is called that already."));
            return Ok(());
        }
        ensure!(!self.dirs.iter().any(|other| same(&other.now, &to)), "there is a folder {name} there already");
        let line = change("name", Some(base_of(&path).to_owned()), Some(name.to_owned()));
        let step = PlayChange::RenameFolder { key: dir.name.clone(), name: name.to_owned() };
        self.step(step, &in_dir(dir_of(&path), name), String::new(), vec![line]);
        self.dir_moved(&dir.now, &to);
        Ok(())
    }

    /// How many decks are in the folder at `now`, as the answer leaves them.
    fn decks_now_in(&self, now: &str) -> usize {
        let on_desk = |key: &str| self.decks.iter().find(|draft| draft.key == key);
        let listed = self.context.decks.iter().filter(|deck| on_desk(&deck.key).is_none()).filter(|deck| {
            // Where its own folder is now.
            let own = card::play::folder_of(&deck.key);
            self.dirs.iter().find(|dir| dir.name == own).is_some_and(|dir| dir.now == now || is_in(&dir.now, now))
        });
        let drafts = self.decks.iter().filter(|draft| !draft.archived).filter(|draft| {
            let own = deck_key(&draft.folder, &draft.dir);
            own == now || is_in(&own, now)
        });
        listed.count() + drafts.count()
    }

    pub(super) fn remove_folder(&mut self, action: &Value) -> anyhow::Result<()> {
        let dir = self.dir_named(action)?;
        let path = split_key(&dir.now).map_or("", |(_, dir)| dir).to_owned();
        let decks = self.decks_now_in(&dir.now);
        ensure!(
            decks == 0,
            "the folder {path} has {}, so it stays: only an empty one can be removed",
            crate::ui::count(decks, "deck", "decks")
        );
        let inside = self.dirs.iter().any(|other| is_in(&other.now, &dir.now));
        ensure!(!inside, "the folder {path} has folders in it, so it stays: only an empty one can be removed");
        let line = change("•", None, Some("Removed: it was empty".into()));
        self.step(PlayChange::RemoveFolder { key: dir.name.clone() }, &path, String::new(), vec![line]);
        self.dirs.retain(|other| other.name != dir.name);
        Ok(())
    }

    pub(super) fn rename_collection(&mut self, action: &Value) -> anyhow::Result<()> {
        let asked = text_of(action, "name").context("no new name given")?.to_owned();
        let at = self.collection(collection_named(action))?;
        let name = self.free_name(&asked, Some(at));
        let draft = &mut self.collections[at];
        if draft.collection.name == name {
            self.said.push(format!("The collection is called {name} already."));
            return Ok(());
        }
        draft.collection.name = name.clone();
        // One the answer makes is made with it.
        draft.renamed = draft.before.is_some();
        if name != asked {
            self.said.push(format!("Another collection is called {asked}, so this one is {name}."));
        }
        Ok(())
    }
}
