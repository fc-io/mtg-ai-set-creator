//! The open game's cards drawn as of the set's version it started from
//! (`card::frozen`), as the draft view's are (`draft_view/frozen.rs`):
//! from the live set while nothing they are drawn from changed, else from
//! the snapshot of that commit. Read when a game opens, and again in the
//! background when the watcher sees one of its files change. A game from
//! before games were pinned is drawn from the live set as before.
use super::GameView;
use card::frozen::Frozen;
use card::game::Game;
use gpui_kit::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The open game's [`Frozen`], with the game's id.
#[derive(Default)]
pub(super) struct Pinned {
    of: Option<(String, Frozen)>,
    /// Bumped by each refresh, so an older one finishing late is dropped.
    generation: u64,
}

impl Pinned {
    /// Where `game`'s cards in the set at `root` are drawn from.
    pub(super) fn of(root: &Path, game: &Game) -> Pinned {
        Pinned { of: Some((game.id.clone(), Frozen::for_game(root, game))), generation: 0 }
    }

    /// The open game's (the last one opened), when it is pinned.
    fn get(&self) -> Option<&Frozen> {
        self.of.as_ref().map(|(_, frozen)| frozen).filter(|frozen| frozen.commit().is_some())
    }
}

impl GameView {
    /// `game`, a new one, pinned to the set's version its cards come from
    /// ([`card::frozen::pin`]: recording their files first if they
    /// changed). Unpinned when the set's history can't record one.
    pub(super) fn pinned(&self, mut game: Game) -> Game {
        game.commit = card::frozen::pin(&self.root, &game.cards).commit();
        game
    }

    /// The folder the open game's cards are drawn from: the snapshot of
    /// its commit when the set changed since, else the set.
    pub(super) fn card_root(&self) -> &Path {
        self.frozen.get().map_or(&self.root, Frozen::root)
    }

    /// The set settings the open game's cards are drawn and named with.
    pub(super) fn card_set(&self) -> &card::SetMeta {
        self.frozen.get().map_or(&self.set, Frozen::set)
    }

    /// The watcher saw `paths` change: look again, in the background, if
    /// that may change what the open game's cards are drawn from.
    pub(super) fn refresh_frozen(&mut self, paths: &HashSet<PathBuf>, cx: &mut Context<Self>) {
        let Some((id, frozen)) = &self.frozen.of else { return };
        if frozen.commit().is_none() || !frozen.affected_by(paths.iter().map(PathBuf::as_path)) {
            return;
        }
        let (id, mut frozen) = (id.clone(), frozen.clone());
        let paths: Vec<PathBuf> = paths.iter().cloned().collect();
        self.frozen.generation += 1;
        let generation = self.frozen.generation;
        let task = cx.background_spawn(async move {
            frozen.refresh(paths.iter().map(PathBuf::as_path));
            frozen
        });
        cx.spawn(async move |this, cx| {
            let frozen = task.await;
            this.update(cx, |v, cx| {
                if v.frozen.generation == generation && v.frozen.of.as_ref().is_some_and(|(of, _)| *of == id) {
                    v.frozen.of = Some((id, frozen));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::super::{GameView, Who};
    use gpui_kit::{AppContext as _, TestAppContext};
    use std::fs;
    use std::path::Path;

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[gpui_kit::test]
    fn a_new_game_is_pinned_and_keeps_its_art_when_the_file_changes(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        write(root, "set.toml", "name = 'Test'\n");
        write(root, "card/bear.toml", "name = 'Bear'\ntype_line = 'Creature — Bear'\nmana_cost = '{1}{G}'\n");
        write(root, "card art/Bear.png", "old bear");
        let view = cx.new(|cx| GameView::new(root.to_owned(), cx));
        view.update(cx, |v, cx| {
            v.setup.who = [Who::You, Who::You];
            v.setup.first = Some(0);
            v.start(cx).unwrap();
            let game = v.game.as_ref().unwrap();
            let commit = game.commit.clone().expect("pinned when it starts");
            let history = card::history::History::open(root).unwrap();
            assert_eq!(history.file_at(&commit, "card art/Bear.png").unwrap().unwrap(), b"old bear");
            assert_eq!(v.card_root(), root, "nothing changed: drawn from the set");
        });
        write(root, "card art/Bear.png", "new bear");
        view.update(cx, |v, cx| v.files_changed(&[root.join("card art/Bear.png")].into(), None, cx));
        cx.run_until_parked();
        view.update(cx, |v, _| {
            let commit = v.game.as_ref().unwrap().commit.clone().unwrap();
            assert_eq!(v.card_root(), root.join(card::frozen::snapshot::DIR).join(commit));
            assert_eq!(fs::read_to_string(v.card_root().join("card art/Bear.png")).unwrap(), "old bear");
        });
    }
}
