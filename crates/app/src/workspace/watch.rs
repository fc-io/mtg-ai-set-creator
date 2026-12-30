//! Following the project folder: files created, written, deleted or
//! renamed outside the app (Finder, a shell, another editor, `git`, the
//! agent) show at once in the file tree, the set, the open tabs, the set
//! overview and every image of an art file.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use card::project as files;
use card::watch::Debounce;
use futures::StreamExt as _;
use gpui_kit::*;
use notify::Watcher as _;

use super::{TabItem, Workspace, WorkspaceKind};

/// A batch of paths from one watcher event, and when it came.
type Event = (Instant, Vec<PathBuf>);

/// Whether a watcher event can change what the app shows: reads don't.
fn is_relevant(event: &notify::Event) -> bool {
    !matches!(event.kind, notify::EventKind::Access(_))
}

/// Whether the app ignores changes to `path`: anything in `.git` or the
/// app's own `.mtg` (the history).
fn is_ignored(path: &Path) -> bool {
    path.components().any(|part| part.as_os_str() == ".git" || part.as_os_str() == card::history::APP_DIR)
}

/// Starts watching `root` recursively, sending each relevant event's paths.
pub(super) fn start(
    root: &Path,
    tx: futures::channel::mpsc::UnboundedSender<Event>,
) -> notify::Result<notify::RecommendedWatcher> {
    let whole = root.to_path_buf();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        // Lost track (dropped events, an overflow): the whole folder, so
        // what was found about its links is looked at again.
        let event = match event {
            Ok(event) if !event.need_rescan() => event,
            _ => {
                tx.unbounded_send((Instant::now(), vec![whole.clone()])).ok();
                return;
            }
        };
        if !is_relevant(&event) {
            return;
        }
        // The private display preference is read with set.toml. Notify
        // other windows without exposing other files in .mtg.
        let paths: Vec<PathBuf> = event
            .paths
            .into_iter()
            .map(|p| {
                if p.ends_with(card::set_symbol::appearance::LOCAL)
                    && let Some(root) = p.parent().and_then(Path::parent)
                {
                    return root.join(files::SET_FILE);
                }
                p
            })
            .filter(|p| !is_ignored(p))
            .collect();
        if !paths.is_empty() {
            tx.unbounded_send((Instant::now(), paths)).ok();
        }
    })?;
    watcher.watch(root, notify::RecursiveMode::Recursive)?;
    Ok(watcher)
}

/// The next burst of changes from `rx`, once it settles ([`Debounce`]),
/// with `sleep` to wait; `None` when the watcher is gone. Every event
/// already waiting joins the burst at once: those that came while the
/// app took in the last burst are one burst, not one each. A burst
/// counts from `since` at the earliest (when the app finished the last
/// one), so what came meanwhile settles first and the window draws
/// between the two.
pub(super) async fn next_burst<F: std::future::Future<Output = ()>>(
    rx: &mut futures::channel::mpsc::UnboundedReceiver<Event>,
    since: Instant,
    sleep: impl Fn(std::time::Duration) -> F,
) -> Option<HashSet<PathBuf>> {
    let (at, first) = rx.next().await?;
    let mut paths: HashSet<PathBuf> = first.into_iter().collect();
    let mut burst = Debounce::start(at.max(since));
    loop {
        while let Ok((at, more)) = rx.try_recv() {
            burst.event(at);
            paths.extend(more);
        }
        let wait = burst.remaining(Instant::now());
        if wait.is_zero() {
            return Some(paths);
        }
        sleep(wait).await;
    }
}

impl Workspace {
    /// Watches the project folder, and takes in each burst of changes once
    /// it settles ([`Debounce`]: 100 ms after the last event, 500 ms after
    /// the first at most).
    pub(super) fn watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Event>();
        match start(&root, tx) {
            Ok(watcher) => self._watcher = Some(watcher),
            Err(err) => {
                eprintln!("mtg-ai-set-creator: can't watch {}: {err}", root.display());
                self._watcher = None;
                self._watch_task = None;
                return;
            }
        }
        self._watch_task = Some(cx.spawn_in(window, async move |this, cx| {
            let executor = cx.background_executor().clone();
            let mut since = Instant::now();
            while let Some(paths) = next_burst(&mut rx, since, |wait| executor.timer(wait)).await {
                let changed = this.update_in(cx, |this, window, cx| this.files_changed(paths, window, cx));
                if changed.is_err() {
                    break;
                }
                since = Instant::now();
            }
        }));
    }

    pub(super) fn files_changed(&mut self, paths: HashSet<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        match self.kind() {
            WorkspaceKind::Set => {}
            WorkspaceKind::Constructed => return self.library_changed(&paths, window, cx),
            WorkspaceKind::Limited => return,
        }
        let root = self.root(cx);
        let list: Vec<PathBuf> = paths.iter().cloned().collect();
        self.links_changed(&paths, cx);
        self.schedule_history_commit(&list, &root, cx);
        self.cards_changed(&list, window, cx);
        // The set's keywords and its language's dictionary
        // (`locales/sv.toml`) are read with set.toml.
        let keywords_dir = card::folders::keywords_dir(&root);
        let locales_dir = root.join(card::lang::LOCALES_DIR);
        let type_dir = root.join(card::card_types::DIR);
        let types_changed = paths.iter().any(|path| path.starts_with(&type_dir));
        // The set's own checks too, and the lore when one reads its
        // creature types.
        let lore_dir = card::folders::lore_dir(&root);
        let lore_checked = self.project.read(cx).set.checks.uses_lore();
        let set_changed = types_changed
            || paths.contains(&root.join(files::SET_FILE))
            || paths.contains(&root.join(card::goals::GOALS_FILE))
            || paths.contains(&root.join(card::checks::CHECKS_FILE))
            || (lore_checked && paths.iter().any(|path| path.starts_with(&lore_dir)))
            || paths.iter().any(|path| path.starts_with(&keywords_dir) || path.starts_with(&locales_dir));
        if set_changed {
            self.project.update(cx, |project, cx| {
                project.reload_set();
                cx.notify();
            });
        }
        if self.styles_changed(&paths, cx) {
            self.refresh_art_style_choices(cx);
        }
        let images = crate::live_image::refresh(&paths, window, cx) > 0
            || paths.iter().any(|path| card::art_versions::is_image(path));
        // A changed frame, symbol, font or layout redraws every card.
        let template_dir = root.join(card_render::template::DIR);
        let template = paths.iter().any(|path| path.starts_with(&template_dir));
        if template {
            card_render::invalidate_template(&root);
        }
        if template || set_changed {
            // Every card's image changes.
            self.warm_card_images(window, cx);
        }
        // Cards and lore pages refer to each other ([`card::lore`]): a
        // card's lore follows the pages (and its own text, which the
        // reload takes), a page's references follow the cards. The pages
        // are read once for every card tab.
        let lore_dir = card::folders::lore_dir(&root);
        let pages_changed = paths.iter().any(|path| path.starts_with(&lore_dir));
        // A subfolder of `card/` moved or renamed names only the folder.
        let cards_dir = card::folders::cards_dir(&root);
        let cards_changed = paths
            .iter()
            .any(|path| files::is_card_file(path) || (path.starts_with(&cards_dir) && path.extension().is_none()));
        // The sidebar and Filters tab can be open before any card grid exists.
        if set_changed || cards_changed {
            if self.project.read(cx).original {
                self.check_original(cx);
            }
            self.filters.update(cx, |s, cx| s.set_edited(cx));
        }
        if let Some((set_cards, _)) = &self.set_cards {
            set_cards.update(cx, |set_cards, cx| set_cards.files_changed(&paths, cx));
        }
        // A comment came, went or moved (a sync, a rename), or a card file
        // went (renamed, moved, deleted): the threads are read again
        // (`card::reviews`).
        let reviews_dir = card::reviews::dir(&root);
        let card_gone = paths.iter().any(|path| files::is_card_file(path) && !path.exists());
        if card_gone || paths.iter().any(|path| path.starts_with(&reviews_dir) || reviews_dir.starts_with(path)) {
            self.reviews_changed(cx);
        }
        // Play Mode's Limited, if this set is in it (`drafts/limited.rs`).
        super::drafts::limited::set_files_changed(&root, &paths, cx);
        let pages = std::cell::OnceCell::new();
        for tab in self.all_items() {
            match tab {
                TabItem::Card(tab) => tab.update(cx, |tab, cx| {
                    // Every tab, not only those named: an event can name a
                    // folder (a whole `card/` moved away) or come late.
                    tab.reload_from_disk(window, cx);
                    if types_changed {
                        tab.reload_card_types(cx);
                    }
                    // After the reload, so a card's lore lints are those of
                    // its new text.
                    if pages_changed || (cards_changed && tab.lore_follows_cards(cx)) {
                        // A card's are made from the pages; a page reads its own.
                        let pages =
                            if tab.is_card() { pages.get_or_init(|| card::lore::pages(&root)).as_slice() } else { &[] };
                        tab.refresh_lore_with(pages, cx);
                    }
                    if images || template {
                        tab.refresh_art_versions(cx);
                    }
                    if images || template {
                        cx.notify();
                    }
                }),
                TabItem::Overview(view) if template => view.update(cx, |_, cx| cx.notify()),
                TabItem::Cards(view) if template => view.update(cx, |_, cx| cx.notify()),
                TabItem::Print(view) => view.update(cx, |view, cx| view.files_changed(&paths, cx)),
                TabItem::SetSymbol(view) => view.update(cx, |view, cx| {
                    if cards_changed {
                        view.refresh_sample(cx);
                    }
                    if set_changed
                        || template
                        || paths.iter().any(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")))
                    {
                        view.reload(cx);
                    }
                }),
                TabItem::Image(_)
                | TabItem::Overview(_)
                | TabItem::Cards(_)
                | TabItem::Issues(_)
                | TabItem::Compare(_)
                | TabItem::Archive(_)
                | TabItem::Timeline(_)
                | TabItem::News(_)
                | TabItem::Settings(_)
                | TabItem::Filters(_)
                | TabItem::Resolve(_)
                | TabItem::AiPrompts(_)
                | TabItem::Licenses(_)
                | TabItem::Setup(_)
                | TabItem::FormatCards(_)
                | TabItem::Games(_)
                | TabItem::Limited(_)
                | TabItem::Decks(_) => {}
                TabItem::ArtStyles(view) => view.update(cx, |view, cx| view.files_changed(&paths, cx)),
                TabItem::Keywords(view) => view.update(cx, |view, cx| view.files_changed(&paths, window, cx)),
            }
        }
        // The search index (and the filter's facts) in the background.
        self.refresh_entries_soon(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{Event, Instant, Path, PathBuf, is_ignored, is_relevant, next_burst, start};
    use std::cell::RefCell;
    use std::collections::HashSet;
    use std::time::Duration;

    fn paths(names: &[&str]) -> HashSet<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn events_that_queued_up_while_the_app_was_busy_are_one_burst() {
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Event>();
        let long_ago = Instant::now() - Duration::from_secs(2);
        for name in ["card/a.toml", "card/b.toml", "card art/a.png"] {
            tx.unbounded_send((long_ago, vec![PathBuf::from(name)])).unwrap();
        }
        let waits = RefCell::new(Vec::new());
        let burst = futures::executor::block_on(next_burst(&mut rx, long_ago, |wait| {
            waits.borrow_mut().push(wait);
            async {}
        }));
        assert_eq!(burst, Some(paths(&["card/a.toml", "card/b.toml", "card art/a.png"])));
        assert!(waits.borrow().is_empty(), "settled long ago: taken in at once");
        drop(tx);
        let none = futures::executor::block_on(next_burst(&mut rx, long_ago, |_| async {}));
        assert_eq!(none, None, "the watcher is gone");
    }

    #[test]
    fn a_burst_that_came_during_the_last_settles_after_it() {
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Event>();
        let finished = Instant::now();
        // Came while the last burst was being taken in.
        tx.unbounded_send((finished - Duration::from_millis(300), vec![PathBuf::from("card/a.toml")])).unwrap();
        let waits = RefCell::new(Vec::new());
        let burst = futures::executor::block_on(next_burst(&mut rx, finished, |wait| {
            std::thread::sleep(wait);
            // Another event comes as the first wait ends: it waits again.
            if waits.borrow().is_empty() {
                tx.unbounded_send((Instant::now(), vec![PathBuf::from("card/b.toml")])).unwrap();
            }
            waits.borrow_mut().push(wait);
            async {}
        }));
        assert_eq!(burst, Some(paths(&["card/a.toml", "card/b.toml"])));
        let waits = waits.borrow();
        assert!(waits.len() >= 2, "waited for the burst to settle: {waits:?}");
        assert!(waits[0] > Duration::from_millis(50), "counted from the end of the last burst: {waits:?}");
    }

    /// Waits up to two seconds for an event naming `path`.
    fn saw(rx: &mut futures::channel::mpsc::UnboundedReceiver<Event>, path: &Path) -> bool {
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            while let Ok((_, paths)) = rx.try_recv() {
                if paths.iter().any(|p| p == path) {
                    return true;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn the_watcher_sees_art_written_over_renamed_over_and_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let root = card::platform::canonical(dir.path()).unwrap();
        let art_dir = root.join("art");
        std::fs::create_dir_all(&art_dir).unwrap();
        let art = art_dir.join("serra_angel.png");
        std::fs::write(&art, b"old").unwrap();
        let stamp = card::watch::FileStamp::of(&art);
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        let _watcher = start(&root, tx).unwrap();
        // FSEvents can report what happened just before it started.
        std::thread::sleep(Duration::from_millis(300));
        while rx.try_recv().is_ok() {}

        std::fs::write(&art, b"a new image").unwrap();
        assert!(saw(&mut rx, &art), "written in place");
        assert_ne!(card::watch::FileStamp::of(&art), stamp);

        let temp = art_dir.join(".serra_angel.png.tmp");
        std::fs::write(&temp, b"renamed over").unwrap();
        std::fs::rename(&temp, &art).unwrap();
        assert!(saw(&mut rx, &art), "renamed over");

        let nested = root.join("art/old/deeper");
        std::fs::create_dir_all(&nested).unwrap();
        // inotify (Linux) watches a new folder only once it has seen it made,
        // so a file written into it at once can go unseen; FSEvents has no gap.
        #[cfg(not(target_os = "macos"))]
        std::thread::sleep(Duration::from_millis(300));
        std::fs::write(nested.join("x.png"), b"x").unwrap();
        assert!(saw(&mut rx, &nested.join("x.png")), "in a new nested folder");

        std::fs::remove_file(&art).unwrap();
        assert!(saw(&mut rx, &art), "deleted");
    }

    #[test]
    fn git_internals_and_reads_are_ignored() {
        assert!(is_ignored(Path::new("/set/.git/index")));
        assert!(is_ignored(Path::new("/set/.mtg/history.git/index")));
        assert!(!is_ignored(Path::new("/set/cards/a.toml")));
        let read = notify::Event::new(notify::EventKind::Access(notify::event::AccessKind::Any));
        assert!(!is_relevant(&read));
        let write = notify::Event::new(notify::EventKind::Modify(notify::event::ModifyKind::Any));
        assert!(is_relevant(&write));
    }
}
