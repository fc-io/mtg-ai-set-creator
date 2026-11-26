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

use super::{TabItem, Workspace};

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
fn start(
    root: &Path,
    tx: futures::channel::mpsc::UnboundedSender<Event>,
) -> notify::Result<notify::RecommendedWatcher> {
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        if !is_relevant(&event) {
            return;
        }
        let paths: Vec<PathBuf> = event.paths.into_iter().filter(|p| !is_ignored(p)).collect();
        if !paths.is_empty() {
            tx.unbounded_send((Instant::now(), paths)).ok();
        }
    })?;
    watcher.watch(root, notify::RecursiveMode::Recursive)?;
    Ok(watcher)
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
            while let Some((at, first)) = rx.next().await {
                let mut paths: HashSet<PathBuf> = first.into_iter().collect();
                let mut burst = Debounce::start(at);
                loop {
                    let wait = burst.remaining(Instant::now());
                    if wait.is_zero() {
                        break;
                    }
                    cx.background_executor().timer(wait).await;
                    while let Ok((at, more)) = rx.try_recv() {
                        burst.event(at);
                        paths.extend(more);
                    }
                }
                let changed = this.update_in(cx, |this, window, cx| this.files_changed(paths, window, cx));
                if changed.is_err() {
                    break;
                }
            }
        }));
    }

    pub(super) fn files_changed(&mut self, paths: HashSet<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let list: Vec<PathBuf> = paths.iter().cloned().collect();
        self.schedule_history_commit(&list, &root, cx);
        self.cards_changed(&list, window, cx);
        if paths.contains(&root.join(files::SET_FILE)) {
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
        if template || paths.contains(&root.join(files::SET_FILE)) {
            // Every card's image changes.
            self.warm_card_images(window, cx);
        }
        // Cards and lore pages refer to each other ([`card::lore`]).
        let lore_dir = card::folders::lore_dir(&root);
        let lore = paths.iter().any(|path| path.starts_with(&lore_dir) || files::is_card_file(path));
        for tab in self.all_items() {
            match tab {
                TabItem::Card(tab) => tab.update(cx, |tab, cx| {
                    // Every tab, not only those named: an event can name a
                    // folder (a whole `card/` moved away) or come late.
                    tab.reload_from_disk(window, cx);
                    // After the reload, so a card's lore lints are those of
                    // its new text.
                    if lore {
                        tab.refresh_lore(cx);
                    }
                    if images || template {
                        tab.refresh_art_versions(cx);
                    }
                    if images || template {
                        cx.notify();
                    }
                }),
                TabItem::Overview(overview) => overview.update(cx, |overview, cx| {
                    overview.files_changed(&paths, cx);
                    if template {
                        cx.notify();
                    }
                }),
                TabItem::Print(view) => view.update(cx, |view, cx| view.files_changed(&paths, cx)),
                TabItem::Image(_)
                | TabItem::Archive(_)
                | TabItem::Timeline(_)
                | TabItem::Settings(_)
                | TabItem::Filters(_)
                | TabItem::Resolve(_)
                | TabItem::AiPrompts(_)
                | TabItem::Setup(_) => {}
                TabItem::ArtStyles(view) => view.update(cx, |view, cx| view.files_changed(&paths, cx)),
            }
        }
        self.refresh_entries_from(cx);
        self.sync_filter_facts(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{Event, Instant, Path, is_ignored, is_relevant, start};
    use std::time::Duration;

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
