//! The Create New Art Style page (Set ▸ Create New Art Style…,
//! `docs/art-styles.md`): a blank style from a name
//! ([`card::art_styles::create_blank`]) or a copy of any style the set can
//! use, its own or a built-in ([`card::art_styles::duplicate`]). It only
//! ever writes new files; the workspace commits each and opens it on its
//! TOML ([`ArtStyleCreatorEvent::Created`]). Editing a style, the set's
//! default and drawing in a style are on the style file's own tab
//! ([`crate::art_styles_view`]) and the Set menu. It reads the folder
//! again when files change ([`ArtStyleCreator::files_changed`]).

mod render;

use std::path::{Path, PathBuf};

use card::art_styles::{self, StyleEntry};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

/// The tab's path: no file, a name of its own in `.mtg/` (as it was for
/// the Art Styles tab before, so open sessions keep it).
pub const TAB_FILE: &str = ".mtg/art-styles";

/// The page's buttons: making new styles, nothing that changes one.
pub const CREATE: &str = "Create";
pub const DUPLICATE: &str = "Duplicate";
pub const FROM_LORE: &str = "Write one from the lore (Agent)";
#[cfg(test)]
pub const ACTIONS: [&str; 3] = [CREATE, DUPLICATE, FROM_LORE];

/// What the workspace does for the page.
#[derive(Clone, Debug, PartialEq)]
pub enum ArtStyleCreatorEvent {
    /// A new style file was written: commit `history`, open it on its
    /// TOML with the cursor in `field`.
    Created { path: PathBuf, history: String, field: &'static str },
    /// Opens a style's file in its tab (a style's name clicked).
    Open(PathBuf),
    /// Asks the agent for a new style from the lore.
    WriteFromLore,
}

impl EventEmitter<ArtStyleCreatorEvent> for ArtStyleCreator {}

pub struct ArtStyleCreator {
    root: PathBuf,
    path: PathBuf,
    styles: Vec<StyleEntry>,
    /// The new style's name, made the first time the page draws.
    name: Option<Entity<InputState>>,
    /// What went wrong last, under the Create button.
    message: Option<SharedString>,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl ArtStyleCreator {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            path: root.join(TAB_FILE),
            styles: art_styles::list(root),
            name: None,
            message: None,
            scroll: ScrollHandle::new(),
            _subscriptions: Vec::new(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads the styles again when a file in `art styles/` changed.
    pub fn files_changed(&mut self, paths: &std::collections::HashSet<PathBuf>, cx: &mut Context<Self>) {
        let dir = card::folders::art_styles_dir(&self.root);
        if paths.iter().any(|path| path.starts_with(&dir)) {
            self.styles = art_styles::list(&self.root);
            cx.notify();
        }
    }

    fn sync_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.name.is_some() {
            return;
        }
        let state = cx.new(|cx| InputState::new(window, cx).placeholder("e.g. Ink wash"));
        self._subscriptions.push(cx.subscribe(&state, |this, state, event: &InputEvent, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => {
                let name = state.read(cx).value().to_string();
                this.create(&name, cx);
            }
            _ => {}
        }));
        self.name = Some(state);
    }

    /// The name typed, trimmed.
    fn typed(&self, cx: &App) -> String {
        self.name.as_ref().map(|name| name.read(cx).value().trim().to_string()).unwrap_or_default()
    }

    /// Writes a blank style named `name`.
    pub fn create(&mut self, name: &str, cx: &mut Context<Self>) {
        let written = art_styles::create_blank(&self.root, name);
        self.created(written, |rel| format!("Create {rel}"), "prompt", cx);
    }

    /// Writes a copy of style `id` (the set's file or the built-in).
    pub fn duplicate(&mut self, id: &str, cx: &mut Context<Self>) {
        let written = art_styles::duplicate(&self.root, id);
        let from = self.styles.iter().find(|entry| entry.id == id).map(|entry| entry.label().to_string());
        let from = from.unwrap_or_else(|| id.to_string());
        self.created(written, |rel| format!("Duplicate {from} as {rel}"), "name", cx);
    }

    fn created(
        &mut self,
        written: anyhow::Result<PathBuf>,
        history: impl FnOnce(String) -> String,
        field: &'static str,
        cx: &mut Context<Self>,
    ) {
        match written {
            Ok(path) => {
                self.message = None;
                self.styles = art_styles::list(&self.root);
                let history = history(card::paths::rel(&self.root, &path));
                cx.emit(ArtStyleCreatorEvent::Created { path, history, field });
            }
            Err(err) => self.message = Some(format!("Couldn't write the style: {err:#}").into()),
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{ACTIONS, ArtStyleCreator, ArtStyleCreatorEvent};
    use card::art_styles;
    use gpui_kit::{AppContext as _, TestAppContext};

    #[test]
    fn the_page_only_makes_new_styles() {
        for action in ACTIONS {
            let action = action.to_lowercase();
            for word in ["edit", "reset", "default", "draw", "use as"] {
                assert!(!action.contains(word), "{action}");
            }
        }
    }

    #[gpui_kit::test]
    fn creating_and_duplicating_write_new_files_only(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let view = cx.new(|_| ArtStyleCreator::new(&root));
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = events.clone();
        cx.update(|cx| {
            cx.subscribe(&view, move |_, event: &ArtStyleCreatorEvent, _| seen.borrow_mut().push(event.clone()))
                .detach()
        });
        view.update(cx, |view, cx| {
            view.create("Ink", cx);
            view.duplicate("noir", cx);
            view.duplicate("noir", cx);
        });
        let folder = card::folders::art_styles_dir(&root);
        let created: Vec<_> = events
            .borrow()
            .iter()
            .map(|event| match event {
                ArtStyleCreatorEvent::Created { path, history, field } => {
                    (card::paths::rel(&folder, path), history.clone(), *field)
                }
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            created,
            [
                ("ink.toml".into(), "Create art styles/ink.toml".into(), "prompt"),
                ("noir-2.toml".into(), "Duplicate Noir as art styles/noir-2.toml".into(), "name"),
                ("noir-3.toml".into(), "Duplicate Noir as art styles/noir-3.toml".into(), "name"),
            ]
        );
        // The built-in is never written into the set.
        assert!(!folder.join("noir.toml").exists());
        let names: Vec<_> =
            ["noir-2", "noir-3"].iter().map(|id| art_styles::find(&root, id).unwrap().style.name).collect();
        assert_eq!(names, ["Noir copy", "Noir copy 2"]);
    }
}
