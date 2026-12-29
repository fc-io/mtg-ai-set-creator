//! Go to File… (`⌘P`) in Limited: what the tree has of every added set,
//! folded or not. Its Pick order, Set analytics and lobbies, its events
//! (closed ones too) with your saved builds, and its unfinished games. An
//! event is found by its name, format, booster and set; a game by its name.
//! A set's own files are its editor's to find.
//!
//! Events are read in the background, so those of a set not looked at yet
//! join the open picker once they are ([`Workspace::refresh_limited_finder`]).

use std::cmp::Reverse;

use super::super::finder_rank::{FinderIndex, Target};
use super::super::games::{GAMES, LOBBY_LABEL};
use super::super::palette::{OpenPalette, PaletteKind};
use super::tree::{ANALYTICS, LOBBY, PICK_ORDER};
use super::*;
use crate::palette::{Palette, PaletteItem};

/// The files opened lately come first among equal matches.
const RECENT_BOOST: i32 = 8;

type Rows = (Vec<PathBuf>, Vec<PaletteItem>);

fn index(items: &[PaletteItem]) -> FinderIndex {
    let target = |item: &PaletteItem| Target {
        label: item.label.clone(),
        aliases: item.aliases.clone(),
        path: item.detail.clone(),
        text: item.extra.clone(),
        parent: None,
        boost: item.boost,
    };
    FinderIndex::new(items.iter().map(target).collect())
}

impl Workspace {
    pub(in crate::workspace) fn toggle_limited_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.palette, Some(OpenPalette { kind: PaletteKind::Files(_), .. })) {
            self.close_palette(window, cx);
            return;
        }
        let unread = self.limited_sets().iter().filter(|set| !set.missing && self.events_of(&set.root).is_none());
        let unread: Vec<PathBuf> = unread.map(|set| set.root.clone()).collect();
        for root in unread {
            self.read_events(&root, None, cx);
        }
        let (paths, items) = self.limited_finder_rows(cx);
        let index = index(&items);
        let view = cx.new(|cx| {
            Palette::new("Go to an event, build, game or page…", "Nothing matches", items, window, cx)
                .with_split()
                .with_ranker(move |query| index.rank(query))
        });
        self.show_palette(view, PaletteKind::Files(paths), window, cx);
    }

    /// Events or games were read: the open picker has them too, on the row
    /// it was on.
    pub(in crate::workspace) fn refresh_limited_finder(&mut self, cx: &mut Context<Self>) {
        if self.limited.is_none() || !matches!(&self.palette, Some(open) if matches!(open.kind, PaletteKind::Files(_)))
        {
            return;
        }
        let (paths, items) = self.limited_finder_rows(cx);
        let Some(OpenPalette { view, kind: PaletteKind::Files(old) }) = &mut self.palette else { return };
        let on = view.read(cx).selected_item().and_then(|ix| paths.iter().position(|path| *path == old[ix]));
        let index = index(&items);
        view.update(cx, |view, cx| view.replace(items, move |query| index.rank(query), on, cx));
        *old = paths;
    }

    /// Those opened lately first (newest first), then set by set as the
    /// tree has them, the newest event first.
    fn limited_finder_rows(&self, cx: &App) -> Rows {
        let mut rows: Vec<(PathBuf, PaletteItem)> = Vec::new();
        for set in self.limited_sets().iter().filter(|set| !set.missing) {
            let row = |label: String, tag: &str, more: &str| PaletteItem {
                aliases: vec![format!("{} {label}", set.code), format!("{} {label}", set.name)],
                detail: if more.is_empty() { set.name.clone() } else { format!("{} · {more}", set.name) },
                keys: tag.into(),
                label,
                ..PaletteItem::default()
            };
            let pages = [
                (Spot::PickOrder.path(&set.root), PICK_ORDER),
                (Spot::Analytics.path(&set.root), ANALYTICS),
                (Spot::Lobby.path(&set.root), LOBBY),
                (set.root.join(GAMES), LOBBY_LABEL),
            ];
            rows.extend(pages.map(|(path, label)| (path, row(label.into(), "Page", ""))));
            for event in self.events_of(&set.root).iter().flat_map(|events| events.list.values().rev()) {
                let more = match (event.closed, event.problem.is_some()) {
                    (_, true) => "unreadable".to_owned(),
                    (true, _) => format!("{} · closed", event.deal),
                    (false, _) => format!("{} · {}", event.deal, event.state),
                };
                rows.push((Spot::Event(event.id.clone()).path(&set.root), row(event.name.clone(), "Event", &more)));
                rows.extend((1..=event.builds).map(|n| {
                    let label = format!("Build {n} · {}", event.name);
                    (Spot::Build(event.id.clone(), n).path(&set.root), row(label, "Build", &event.deal))
                }));
            }
            let games = self.games_to_find(&set.root).into_iter();
            rows.extend(games.map(|(path, name)| (path, row(name, "Game", ""))));
        }
        let recent = &self.project.read(cx).recent_files;
        let opened = |path: &PathBuf| recent.iter().position(|recent| recent == path);
        for (path, item) in &mut rows {
            item.boost = if opened(path).is_some() { RECENT_BOOST } else { 0 };
        }
        rows.sort_by_key(|(path, _)| Reverse(opened(path).map(Reverse)));
        rows.into_iter().unzip()
    }
}
