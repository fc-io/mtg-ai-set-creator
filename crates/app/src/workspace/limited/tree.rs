//! Limited's tree: a folder per added set, and in it its Pick order, Set
//! analytics, Events (each with your saved builds), those Closed, then its
//! Active Games ([`super::super::games`]), Draft Lobby and Game Lobby.
//! Nothing is shared below the sets. The rows are live, as the games' are:
//! [`Workspace::project_rows`] asks for them, for the mouse, the keys and
//! the search alike.

use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;

use super::super::file_tree_row::TreeFrame;
use super::super::tree_filter::Query;
use super::*;
use crate::draft_view::EditorTask;
use crate::theme;

pub(super) const PICK_ORDER: &str = "Pick order";
pub(super) const ANALYTICS: &str = "Set analytics";
const EVENTS: &str = "Events";
const CLOSED: &str = "Closed";
pub(super) const LOBBY: &str = "Draft Lobby";

/// What a menu's item does with the row's path.
type Act = fn(&mut Workspace, &Path, &mut Window, &mut Context<Workspace>) -> anyhow::Result<()>;

/// An item that does `act`, its error shown in the status bar.
fn item(this: &WeakEntity<Workspace>, label: &'static str, path: &Path, act: Act) -> PopupMenuItem {
    let (this, path) = (this.clone(), path.to_path_buf());
    PopupMenuItem::new(label).on_click(move |_, window, cx| {
        this.update(cx, |this, cx| {
            let result = act(this, &path, window, cx);
            this.say_error(result, cx);
        })
        .ok();
    })
}

fn open_spot(this: &mut Workspace, root: &Path, spot: Spot, window: &mut Window, cx: &mut Context<Workspace>) {
    this.open_path(spot.path(root), window, cx);
}

/// A set's right-click menu.
fn set_menu(menu: PopupMenu, this: &WeakEntity<Workspace>, root: &Path, missing: bool) -> PopupMenu {
    let menu = match missing {
        true => menu,
        false => menu
            .item(item(this, LOBBY, root, |this, root, window, cx| {
                open_spot(this, root, Spot::Lobby, window, cx);
                Ok(())
            }))
            .item(item(this, "Game Lobby", root, |this, root, window, cx| this.open_set_lobby(root, None, window, cx)))
            .item(item(this, "Pick Order", root, |this, root, window, cx| {
                open_spot(this, root, Spot::PickOrder, window, cx);
                Ok(())
            }))
            .item(item(this, "Set Analytics", root, |this, root, window, cx| {
                open_spot(this, root, Spot::Analytics, window, cx);
                Ok(())
            }))
            .item(PopupMenuItem::separator())
            .item(item(this, "Open Set in Editor", root, |_, root, _, cx| {
                cx.emit(LimitedEvent::Editor(root.to_path_buf(), EditorTask::SetPage));
                Ok(())
            })),
    };
    let menu = menu
        .item(item(this, "Copy Path", root, |this, root, _, cx| {
            this.copy_tree_path(root, false, cx);
            Ok(())
        }))
        .when(missing, |menu| {
            menu.item(item(this, "Open a Set…", root, |_, root, _, cx| {
                cx.emit(LimitedEvent::Editor(root.to_path_buf(), EditorTask::OpenSet));
                Ok(())
            }))
        })
        .item(PopupMenuItem::separator());
    menu.item(item(this, "Remove from Limited", root, |this, root, window, cx| {
        this.remove_limited_set(root, window, cx)
    }))
}

/// An event's facts beside the card it is known by.
fn event_tip(
    card: &std::sync::Arc<card::Card>,
    root: &Path,
    facts: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let (card, root) = (card.clone(), root.to_path_buf());
    let set = card::project::load_set(&root).unwrap_or_default();
    let tip = Tooltip::element(move |window, cx| {
        let width = px(120. * crate::zoom::get(cx));
        let image = crate::card_image::play::view(&card, &set, &root, width, "event-tip", window, cx);
        div()
            .debug_selector(|| "event-tip".into())
            .flex()
            .gap_2()
            .child(div().flex_none().child(image))
            .child(facts.clone())
    });
    tip.build(window, cx)
}

impl Workspace {
    /// The rows of the set at `root` above its Active Games: `all`, or
    /// those `query` finds. How many there are but for the folders.
    pub(in crate::workspace) fn push_set_rows(
        &self,
        root: &Path,
        all: bool,
        query: Option<&Query>,
        rows: &mut Vec<Entry>,
    ) -> usize {
        let hits = |text: &str| all || query.is_none_or(|query| query.matches_game(text));
        let Some(set) = self.limited_set(root).filter(|set| !set.missing) else { return 0 };
        let mut found = 0;
        for (spot, label) in [(Spot::PickOrder, PICK_ORDER), (Spot::Analytics, ANALYTICS)] {
            if hits(label) {
                rows.push(Entry { path: spot.path(&set.root), depth: 1, is_dir: false });
                found += 1;
            }
        }
        for (folder, label, closed) in [(Spot::Events, EVENTS, false), (Spot::Closed, CLOSED, true)] {
            let events: Vec<&EventSummary> =
                self.events_of(root).iter().flat_map(|events| events.list.values().rev()).collect();
            let whole = hits(label);
            let mut events = events.into_iter().filter(|event| event.closed == closed).peekable();
            if closed && events.peek().is_none() {
                continue;
            }
            let mut events = events.filter(|event| whole || hits(&format!("{} {}", event.name, event.deal))).peekable();
            if !whole && events.peek().is_none() {
                continue;
            }
            let dir = folder.path(root);
            rows.push(Entry { path: dir.clone(), depth: 1, is_dir: true });
            if query.is_none() && !self.expanded.contains(&dir) {
                continue;
            }
            for event in events {
                let path = Spot::Event(event.id.clone()).path(root);
                rows.push(Entry { path: path.clone(), depth: 2, is_dir: event.builds > 0 });
                found += 1;
                if query.is_some() || self.expanded.contains(&path) {
                    let build = |n| Spot::Build(event.id.clone(), n).path(root);
                    let builds = (1..=event.builds).map(|n| Entry { path: build(n), depth: 3, is_dir: false });
                    rows.extend(builds);
                }
            }
        }
        found
    }

    /// The Draft Lobby's row, if `query` finds it.
    pub(in crate::workspace) fn push_draft_lobby_row(
        &self,
        root: &Path,
        all: bool,
        query: Option<&Query>,
        rows: &mut Vec<Entry>,
    ) -> usize {
        let there = self.limited_set(root).is_some_and(|set| !set.missing);
        if !there || !(all || query.is_none_or(|query| query.matches_game(LOBBY))) {
            return 0;
        }
        rows.push(Entry { path: Spot::Lobby.path(root), depth: 1, is_dir: false });
        1
    }

    /// Whether `path` is an event's row: it opens, and with saved builds
    /// folds too.
    pub(in crate::workspace) fn is_limited_event(&self, path: &Path) -> bool {
        self.limited_spot(path).is_some_and(|(_, spot)| matches!(spot, Spot::Event(_)))
    }

    /// Whether `path`'s row is one the tree can show by now.
    pub(in crate::workspace) fn limited_row_there(&self, path: &Path) -> bool {
        self.limited_spot(path).is_some_and(|(set, spot)| match spot {
            Spot::Event(id) => self.limited_event(&set.root, &id).is_some(),
            _ => true,
        })
    }

    /// Row `ix` of the tree, if it is a set's folder or one of
    /// [`Self::push_set_rows`]'.
    pub(in crate::workspace) fn render_limited_row(
        &self,
        frame: &TreeFrame,
        ix: usize,
        entry: &Entry,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (set, spot) = self.limited_spot(&entry.path)?;
        let colors = theme::colors(cx);
        let path = entry.path.clone();
        let fold = match frame.query.is_some() || self.expanded.contains(&path) {
            true => "▾",
            false => "▸",
        };
        let events = self.events_of(&set.root);
        let counted = |label: &str, closed: bool| match events.filter(|events| events.read) {
            Some(events) => {
                format!("{label} ({})", events.list.values().filter(|event| event.closed == closed).count())
            }
            None => label.to_owned(),
        };
        let event = match &spot {
            Spot::Event(id) => Some(self.limited_event(&set.root, id)?),
            _ => None,
        };
        let (name, icon) = match &spot {
            Spot::Set if set.missing => (format!("{} (missing)", set.name), "▸"),
            Spot::Set => (set.name.clone(), fold),
            Spot::PickOrder => (PICK_ORDER.into(), "≡"),
            Spot::Analytics => (ANALYTICS.into(), "◔"),
            Spot::Events => (counted(EVENTS, false), fold),
            Spot::Closed => (counted(CLOSED, true), fold),
            Spot::Event(_) => (event.map(|event| event.name.clone())?, if entry.is_dir { fold } else { "·" }),
            Spot::Build(_, n) => (format!("Build {n}"), "▤"),
            Spot::Lobby => (LOBBY.into(), "▥"),
        };
        let problem = event.and_then(|event| event.problem.clone()).or_else(|| match spot {
            Spot::Events => events.and_then(|events| events.problem.clone()),
            _ => None,
        });
        // At the row's end: the set's code, how far an event is.
        let end = match &spot {
            Spot::Set => set.code.clone(),
            Spot::Event(_) if problem.is_some() => "unreadable".into(),
            Spot::Event(_) => event
                .map(|event| match event.excluded {
                    true => format!("excluded · {}", event.state),
                    false => event.state.clone(),
                })
                .unwrap_or_default(),
            _ => String::new(),
        };
        let tip: Option<String> = match &spot {
            Spot::Set if set.missing => Some(format!(
                "Its folder isn't at {} any more: it was moved, renamed or deleted, or its disk isn't connected",
                set.root.display()
            )),
            Spot::Set => Some(set.root.display().to_string()),
            _ => problem.clone().or_else(|| event.map(|event| event.facts.clone())),
        };
        let slot = div().id(("limited-fold", ix)).w(px(12.)).flex_none().text_color(colors.icon_muted).child(icon);
        // An event's row opens it, so its builds fold by the arrow alone.
        let folds = event.is_some() && entry.is_dir;
        let slot = slot.when(folds && frame.query.is_none(), |el| {
            let path = path.clone();
            el.debug_selector(|| "limited-fold".into()).on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_expanded(path.clone(), cx);
            }))
        });
        let is_events = spot == Spot::Events;
        let faint = set.missing || matches!(&event, Some(event) if event.closed);
        let row = self
            .tree_row_base(frame, ix, entry, false, window, cx)
            .when(faint, |el| el.text_color(colors.text_placeholder))
            .when(problem.is_some(), |el| el.text_color(colors.error))
            .child(slot)
            .child(self.tree_row_label(name, frame.query.as_ref(), cx))
            .when(!end.is_empty(), |el| {
                el.child(
                    div()
                        .flex_none()
                        .pr_1()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(if problem.is_some() { colors.error } else { colors.text_placeholder })
                        .child(end),
                )
            })
            .when(is_events, |el| el.child(self.new_event_button(ix, &set.root, cx)))
            .when_some(tip, |el, tip| {
                let tip = SharedString::from(tip);
                match event.and_then(|event| event.signature.clone()) {
                    Some(card) => {
                        let root = set.root.clone();
                        el.tooltip(move |window, cx| event_tip(&card, &root, tip.clone(), window, cx))
                    }
                    None => el.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx)),
                }
            });
        let this = cx.entity().downgrade();
        let missing = set.missing;
        Some(match spot {
            Spot::Set => row.context_menu(move |menu, _, _| set_menu(menu, &this, &path, missing)).into_any_element(),
            Spot::Event(_) => {
                let event = event.cloned()?;
                row.context_menu(move |menu, _, _| event_menu(menu, &this, &path, &event)).into_any_element()
            }
            _ => row.into_any_element(),
        })
    }

    /// The Events folder's "+": a new event, in the set's Draft Lobby.
    fn new_event_button(&self, ix: usize, root: &Path, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = theme::colors(cx);
        let path = Spot::Lobby.path(root);
        div()
            .id(("new-event", ix))
            .debug_selector(|| "new-event".into())
            .flex_none()
            .px_1()
            .rounded(px(4.))
            .text_color(colors.text_placeholder)
            .hover(|el| el.bg(colors.ghost_element_active).text_color(colors.text))
            .tooltip(|window, cx| Tooltip::new("New event").build(window, cx))
            .child("+")
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.open_path(path.clone(), window, cx);
            }))
    }

    /// The sidebar heading's right end.
    pub(in crate::workspace) fn render_add_set(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = theme::colors(cx);
        div()
            .id("tree-add-set")
            .debug_selector(|| "tree-add-set".into())
            .cursor_pointer()
            .hover(|el| el.text_color(colors.text))
            .child("Add set +")
            .on_click(cx.listener(|this, _, window, cx| this.ask_add_set(window, cx)))
    }

    /// Under the search box while no set is added.
    pub(in crate::workspace) fn render_no_sets(&self, cx: &App) -> impl IntoElement + use<> {
        div()
            .debug_selector(|| "tree-no-sets".into())
            .px_3()
            .py_2()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(theme::colors(cx).text_placeholder)
            .child("No sets yet: Add set puts one of your sets here, to draft and play it.")
    }
}

/// An event's right-click menu.
fn event_menu(menu: PopupMenu, this: &WeakEntity<Workspace>, path: &Path, event: &EventSummary) -> PopupMenu {
    let on_event = |label: &'static str, act: Act| item(this, label, path, act);
    let copy = on_event("Copy Path", |this, path, _, cx| {
        this.copy_tree_path(path, false, cx);
        Ok(())
    });
    if event.problem.is_some() {
        return menu.item(copy);
    }
    let menu = menu.item(on_event("Open", |this, path, window, cx| {
        this.open_path(path.to_path_buf(), window, cx);
        Ok(())
    }));
    let menu = match (event.closed, event.unfinished) {
        (true, _) => menu.item(on_event("Reopen", |this, path, window, cx| {
            let (root, id) = this.event_at(path)?;
            this.reopen_event(&root, &id, cx)?;
            // A tab that said it is closed opens it now.
            for page in this.limited_pages() {
                if page.read(cx).path() == path {
                    this.load_page(&page, window, cx);
                }
            }
            Ok(())
        })),
        (false, true) => menu.item(on_event("Close", |this, path, window, cx| {
            let (root, id) = this.event_at(path)?;
            this.close_limited_event(&root, &id, window, cx)
        })),
        (false, false) => menu,
    };
    let menu = match event.complete && !event.closed {
        false => menu,
        true => menu.item(on_event(crate::draft_view::same_label(event.format), |this, path, window, cx| {
            let (root, id) = this.event_at(path)?;
            this.same_packs(&root, &id, window, cx)
        })),
    };
    let toggle: Act = |this, path, _, cx| {
        let (root, id) = this.event_at(path)?;
        this.change_event(&root, &id, cx, |d| d.excluded = !d.excluded)
    };
    let menu = match event.ranks {
        false => menu,
        true => menu.item(on_event(crate::draft_view::exclude_label(event.format, event.excluded), toggle)),
    };
    menu.item(PopupMenuItem::separator()).item(copy)
}

impl Workspace {
    /// The set and the ID of the event whose file is `path`.
    pub(super) fn event_at(&self, path: &Path) -> anyhow::Result<(PathBuf, String)> {
        match self.limited_spot(path) {
            Some((set, Spot::Event(id))) => Ok((set.root.clone(), id)),
            _ => anyhow::bail!("That event isn't here any more."),
        }
    }
}
