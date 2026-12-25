//! The open draft's cards drawn as of the set's version it was dealt from
//! (`card::frozen`): from the live set while nothing they are drawn from
//! changed, else from the snapshot of that commit. Read when a draft is
//! activated (at once: a few git commands, or writing its snapshot the
//! first time it needs one), and again in the background when the
//! watcher sees one of its files change. An unpinned draft (dealt before
//! drafts were pinned, or in a set without a usable history) is drawn
//! from the live set as before.
use super::DraftView;
use card::draft::Draft;
use card::frozen::Frozen;
use gpui_kit::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The open draft's [`Frozen`], with the draft's id.
#[derive(Default)]
pub(super) struct Pinned {
    of: Option<(String, Frozen)>,
    /// Bumped by each refresh, so an older one finishing late is dropped.
    generation: u64,
}

impl Pinned {
    /// Where `d`'s cards in the set at `root` are drawn from.
    pub(super) fn of(root: &Path, d: &Draft) -> Pinned {
        Pinned { of: Some((d.id.clone(), Frozen::for_draft(root, d))), generation: 0 }
    }

    /// `d`'s, when it is the draft read and it is pinned.
    fn get(&self, d: &Draft) -> Option<&Frozen> {
        self.of.as_ref().filter(|(id, frozen)| *id == d.id && frozen.commit().is_some()).map(|(_, frozen)| frozen)
    }
}

impl DraftView {
    /// `d`, a new draft, pinned to the set's version its cards are dealt
    /// from ([`card::frozen::pin`]: recording their files first if they
    /// changed). Unpinned when the set's history can't record one.
    pub(super) fn pinned(&self, mut d: Draft) -> Draft {
        d.deal.commit = card::frozen::pin(&self.root, &d.deal.cards).commit();
        d
    }

    /// The folder `d`'s cards are drawn from: the snapshot of its commit
    /// when the set changed since, else the set.
    pub(super) fn frozen_root(&self, d: &Draft) -> &Path {
        self.frozen.get(d).map_or(&self.root, Frozen::root)
    }

    /// The set settings `d`'s cards are drawn with, as of its commit.
    pub(super) fn frozen_set(&self, d: &Draft) -> &card::SetMeta {
        self.frozen.get(d).map_or(&self.set, Frozen::set)
    }

    /// Why `d`'s cards follow the set as it is now, as one line: it isn't
    /// pinned, or some old files couldn't be read.
    #[allow(dead_code)]
    pub(super) fn frozen_note(&self, d: &Draft) -> Option<&str> {
        let (id, frozen) = self.frozen.of.as_ref()?;
        (*id == d.id).then(|| frozen.unpinned_reason()).flatten()
    }

    /// The watcher saw `paths` change: look again, in the background, if
    /// that may change what the open draft's cards are drawn from.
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
    use super::DraftView;
    use card::draft::{Draft, store};
    use gpui_kit::{AppContext as _, TestAppContext};
    use std::fs;
    use std::path::Path;

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// A set whose one card is dealt in a draft pinned as the app pins
    /// one, and saved.
    fn pinned_draft(root: &Path) -> Draft {
        write(root, "set.toml", "name = 'Test'\n");
        write(root, "card/bear.toml", "name = 'Bear'\n");
        write(root, "card art/Bear.png", "old bear");
        card::history::History::open(root).unwrap().commit("Snapshot").unwrap();
        let mut d = Draft { id: store::new_id(), local: true, ..Default::default() };
        d.deal.cards.insert("bear".into(), card::Card::named("Bear"));
        d.deal.copies = vec!["bear".into(); 24];
        d.deal.packs = (0..24).map(|i| vec![i]).collect();
        d.deal.commit = card::frozen::pin(root, &d.deal.cards).commit();
        assert!(d.deal.commit.is_some());
        store::save(root, &d).unwrap();
        d
    }

    fn snapshot(root: &Path, d: &Draft) -> std::path::PathBuf {
        root.join(card::frozen::snapshot::DIR).join(d.deal.commit.as_deref().unwrap())
    }

    #[gpui_kit::test]
    fn a_draft_opened_after_its_cards_art_changed_draws_from_the_snapshot(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let d = pinned_draft(root);
        write(root, "card art/Bear.png", "new bear");
        let view = cx.new(|cx| DraftView::new(root.to_owned(), cx));
        view.update(cx, |v, _| {
            v.activate(store::read(root, &d.id).unwrap(), true);
            assert_eq!(v.card_root(&d), snapshot(root, &d));
            assert_eq!(fs::read_to_string(v.card_root(&d).join("card art/Bear.png")).unwrap(), "old bear");
            assert_eq!(v.frozen_note(&d), None);
            // Any other draft is drawn from the set, as before.
            let other = Draft { id: store::new_id(), ..d.clone() };
            assert_eq!(v.card_root(&other), root);
        });
    }

    #[gpui_kit::test]
    fn the_open_draft_keeps_its_art_when_the_file_changes_while_drafting(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let d = pinned_draft(root);
        let view = cx.new(|cx| DraftView::new(root.to_owned(), cx));
        view.update(cx, |v, _| {
            v.activate(store::read(root, &d.id).unwrap(), true);
            assert_eq!(v.card_root(&d), root, "nothing changed: drawn from the set");
        });
        write(root, "card art/Bear.png", "new bear");
        view.update(cx, |v, cx| v.files_changed(&[root.join("card art/Bear.png")].into(), None, false, cx));
        cx.run_until_parked();
        view.update(cx, |v, _| {
            assert_eq!(v.card_root(&d), snapshot(root, &d));
            assert_eq!(fs::read_to_string(v.card_root(&d).join("card art/Bear.png")).unwrap(), "old bear");
        });
    }
}
