//! What Limited's menu does: on the set of the active tab, else of the
//! tree's selected row, else the only one ([`Workspace::active_limited_set`]).
//! On the active tab's event, [`EventAction`]. And Add Set…, which picks from the sets Play Mode knows, or a folder.

use super::super::palette::PaletteKind;
use super::*;
use crate::draft_view::{EditorTask, EventCommand};
use crate::palette::{Palette, PaletteItem};

actions!(
    workspace,
    [AddLimitedSet, RemoveLimitedSet, OpenDraftLobby, OpenLimitedGames, OpenPickOrder, OpenSetAnalytics]
);

/// Does this with the active tab's event, as its Commands sidebar would.
#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = workspace, no_json)]
pub struct EventAction(pub EventCommand);

impl Workspace {
    /// The handlers only Limited has.
    pub(in crate::workspace) fn limited_actions(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_action(cx.listener(|this, _: &AddLimitedSet, window, cx| this.ask_add_set(window, cx)))
            .on_action(cx.listener(|this, _: &RemoveLimitedSet, window, cx| {
                this.on_limited_set(cx, |this, root, cx| this.remove_limited_set(&root, window, cx))
            }))
            .on_action(cx.listener(|this, _: &OpenLimitedGames, window, cx| {
                this.on_limited_set(cx, |this, root, cx| this.open_set_lobby(&root, None, window, cx))
            }))
            .on_action(cx.listener(|this, action: &EventAction, _, cx| {
                if let Some(event) = this.active_event(cx) {
                    event.update(cx, |event, cx| event.run_command(action.0, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &OpenDraftLobby, window, cx| this.open_page(Spot::Lobby, window, cx)))
            .on_action(cx.listener(|this, _: &OpenPickOrder, window, cx| this.open_page(Spot::PickOrder, window, cx)))
            .on_action(
                cx.listener(|this, _: &OpenSetAnalytics, window, cx| this.open_page(Spot::Analytics, window, cx)),
            )
    }

    fn open_page(&mut self, spot: Spot, window: &mut Window, cx: &mut Context<Self>) {
        self.on_limited_set(cx, |this, root, cx| {
            this.open_path(spot.path(&root), window, cx);
            Ok(())
        });
    }

    fn on_limited_set(
        &mut self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Self, PathBuf, &mut Context<Self>) -> anyhow::Result<()>,
    ) {
        match self.active_limited_set(cx).map(|set| set.root.clone()) {
            Some(root) => {
                let result = act(self, root, cx);
                self.say_error(result, cx);
            }
            None => {
                self.notice = Some("Select a set in the project tree first".into());
                cx.notify();
            }
        }
    }

    /// While no set is added: the buttons that get one.
    pub(in crate::workspace) fn get_limited_set(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.limited_sets().is_empty() {
            return None;
        }
        let button = |id: &'static str, label: &'static str| crate::ui::small_button(id, label, cx).py_1().px_3();
        // Neither needs a set: whichever editor window there is does it.
        let ask = |task: EditorTask| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                cx.emit(LimitedEvent::Editor(this.root(cx), task.clone()));
            })
        };
        let add = button("add-limited-set", "Add Set…")
            .on_click(cx.listener(|this, _, window, cx| this.ask_add_set(window, cx)));
        let open = button("open-a-set", "Open a Set…").on_click(ask(EditorTask::OpenSet));
        let magic = button("add-magic-set", "Add Magic Set…").on_click(ask(EditorTask::AddMagicSet));
        let buttons = [add, open, magic].map(|button| button.test_support());
        Some(crate::ui::row().children(buttons).into_any_element())
    }

    /// Add Set…: the sets Play Mode knows that aren't here, those open in an
    /// editor first, then a folder of the person's choosing.
    pub(in crate::workspace) fn ask_add_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editors = switcher::open_sets(Some(&cx.entity()), cx);
        let candidates = super::super::drafts::candidates(&editors);
        let Some(limited) = self.limited.as_mut() else { return };
        // Sets opened since Play Mode was: known from here on, not added.
        let registered = limited.library.as_ref().map(|library| library.register(&candidates));
        match registered {
            Some(Ok((known, changed, _))) => {
                limited.known = known;
                if changed.changed() {
                    cx.emit(LimitedEvent::Library);
                }
            }
            Some(Err(err)) => eprintln!("mtg-ai-set-creator: can't add to Play Mode's sets: {err:#}"),
            None => drop(limited.known.register(&candidates)),
        }
        let mut sets: Vec<_> =
            limited.known.list().iter().filter(|set| !set.in_limited && !set.is_missing()).cloned().collect();
        let is_open = |path: &Path| editors.iter().any(|open| card::platform::canonical_or_same(open) == path);
        sets.sort_by_key(|set| !is_open(&set.path));
        let mut items: Vec<PaletteItem> = sets
            .iter()
            .map(|set| PaletteItem {
                label: if set.name.trim().is_empty() { set.code.clone() } else { set.name.clone() },
                detail: set.code.clone(),
                keys: if is_open(&set.path) { "open in an editor".into() } else { String::new() },
                extra: set.path.display().to_string(),
                ..PaletteItem::default()
            })
            .collect();
        items.push(PaletteItem { label: "Choose a Set Folder…".into(), ..PaletteItem::default() });
        let paths = sets.into_iter().map(|set| set.path).collect();
        let view = cx.new(|cx| Palette::new("Add a set to Limited…", "No set matches", items, window, cx));
        self.show_palette(view, PaletteKind::AddLimitedSet(paths), window, cx);
    }

    /// The row of Add Set… chosen: a set, or (past them) Choose a Set
    /// Folder….
    pub(in crate::workspace) fn add_set_chosen(
        &mut self,
        path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = path {
            let result = self.add_limited_set(&path, window, cx);
            return self.say_error(result, cx);
        }
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Add Set".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let paths = picked.await.ok().and_then(Result::ok).flatten();
            let Some(path) = paths.and_then(|paths| paths.into_iter().next()) else { return };
            this.update_in(cx, |this, window, cx| this.add_set_chosen(Some(path), window, cx)).ok();
        })
        .detach();
    }
}
