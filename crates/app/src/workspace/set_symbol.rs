//! A set from before the set symbol lived in the template: its
//! `set.toml`'s `symbol = "symbol.svg"` file moves to
//! `template/set-symbol/symbol.svg` when it opens ([`card::set_symbol`]).

use card::set_symbol::{
    self, Migrated, TEMPLATE_SYMBOL,
    appearance::{self, Change},
};
use gpui_kit::*;

use super::{TabItem, Workspace};
use crate::symbol_view::{Event, SymbolView};

impl Workspace {
    pub(super) fn new_set_symbol(&mut self, window: &mut Window, cx: &mut Context<Self>) -> TabItem {
        let root = self.root(cx);
        let view = cx.new(|cx| SymbolView::new(root.clone(), window, cx));
        self._subscriptions.push(cx.subscribe_in(&view, window, move |this, view, event: &Event, window, cx| {
            if this.root(cx) != root {
                return;
            }
            match event {
                Event::Open(rel) => this.open_path(root.join(rel), window, cx),
                Event::Generate(idea) => {
                    view.update(cx, |v, cx| v.generate(idea.clone(), this.art_backend.clone(), cx))
                }
                Event::Created(rel, mark) => {
                    this.files_changed([root.join(rel)].into(), window, cx);
                    this.commit_history_as(Some(format!("Add set symbol {rel}")), mark.clone(), cx);
                }
                Event::Edit(edit) => {
                    this.write_all(cx);
                    let result = appearance::change(&root, edit);
                    if let Ok(Some(path)) = &result {
                        this.files_changed([root.join(card::project::SET_FILE)].into(), window, cx);
                        if !path.ends_with(appearance::LOCAL) {
                            let message = match edit {
                                Change::Use { rel, .. } | Change::Place { rel, .. } => format!("Use set symbol {rel}"),
                                Change::Position([0, 0]) => "Reset set symbol position".to_owned(),
                                Change::Position([x, y]) => format!("Move set symbol to X {x}, Y {y}"),
                                Change::Resize(size) => format!("Resize set symbol to {size}%"),
                                Change::Reset => "Reset set symbol".to_owned(),
                            };
                            this.commit_history(Some(message), cx);
                        }
                    }
                    view.update(cx, |v, cx| v.applied(edit, result.map(|_| ()), cx));
                }
            }
        }));
        TabItem::SetSymbol(view)
    }

    /// Moves the set's root symbol into the template
    /// ([`set_symbol::migrate`]) in a history commit of its own (the
    /// history is held meanwhile, so the opening snapshot can't take half
    /// of it). What to tell the user, if anything happened.
    pub(super) fn migrate_set_symbol(&mut self, root: &std::path::Path, cx: &mut Context<Self>) -> Option<String> {
        if !set_symbol::needs_migration(root) {
            return None;
        }
        let history = self.history.clone();
        let guard = history.as_ref().and_then(|history| history.lock().ok());
        let snapshot = |message: &str| {
            if let Some(history) = &guard
                && history.changed_files().is_ok_and(|changed| !changed.is_empty())
                && let Err(err) = history.commit_by(message, card::history::Author::You)
            {
                eprintln!("mtg-ai-set-creator: history: {err:#}");
            }
        };
        snapshot("Snapshot on opening");
        let told = match set_symbol::migrate(root) {
            Ok(Some(Migrated::Moved(file))) => Some(format!("Moved the set symbol {file} to {TEMPLATE_SYMBOL}")),
            Ok(Some(Migrated::Replaced(file))) => Some(format!(
                "Moved the set symbol {file} to {TEMPLATE_SYMBOL}; the template's old symbol is in the archive"
            )),
            Ok(Some(Migrated::Same(file))) => {
                Some(format!("The set symbol is {TEMPLATE_SYMBOL}; its copy {file} is in the archive"))
            }
            Ok(Some(Migrated::Line)) => None,
            Ok(None) => None,
            Err(err) => Some(format!("Couldn't move the set symbol into the template: {err:#}")),
        };
        snapshot("Move the set symbol into template/set-symbol/");
        drop(guard);
        self.project.update(cx, |project, _| project.reload_set());
        self.refresh_entries_from(cx);
        told
    }
}

#[cfg(test)]
mod tests {
    use super::super::{TabItem, tests::workspace};
    use card::set_symbol::{self, TEMPLATE_SYMBOL};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};

    fn draw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
    }

    fn click(id: &'static str, cx: &mut VisualTestContext) {
        let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("Missing {id}"));
        cx.simulate_click(at.center(), Modifiers::default());
        draw(cx);
    }

    #[gpui_kit::test]
    fn position_and_overlay_are_previewed_and_reset_independently(cx: &mut TestAppContext) {
        use card::set_symbol::appearance::{offset, percent};
        let (view, cx, _dir) = workspace(&["Moon"], cx);
        let root = view.read_with(cx, |v, cx| v.root(cx));
        view.update_in(cx, |w, window, cx| w.open_path(root.join(crate::symbol_view::TAB_FILE), window, cx));
        draw(cx);
        let read = || card::project::load_set(&root).unwrap();
        click("symbol-local", cx);
        click("symbol-size-75", cx);
        click("symbol-left", cx);
        click("symbol-down", cx);
        click("symbol-compare", cx);
        assert_eq!((offset(&read()), percent(&read())), ([0, 0], 100));
        assert!(set_symbol::resolved(&root, &read()).is_none());
        click("symbol-use", cx);
        let design = set_symbol::resolved(&root, &read()).unwrap();
        assert_eq!((offset(&read()), percent(&read())), ([-1, 1], 75));
        let file = root.join("set.toml");
        let before = std::fs::read(&file).unwrap();
        click("symbol-compare", cx);
        assert_eq!(std::fs::read(&file).unwrap(), before);
        click("symbol-center", cx);
        assert_eq!((offset(&read()), percent(&read())), ([0, 0], 75));
        assert_eq!(set_symbol::resolved(&root, &read()).as_ref(), Some(&design));
        click("symbol-right", cx);
        click("symbol-up", cx);
        assert_eq!(offset(&read()), [1, -1]);
        click("symbol-reset", cx);
        assert_eq!((offset(&read()), percent(&read())), ([0, 0], 100));
        assert!(set_symbol::resolved(&root, &read()).is_none() && root.join(design).is_file());
    }

    #[gpui_kit::test]
    fn sizing_a_preview_does_not_change_cards_until_applied_and_reset_keeps_it(cx: &mut TestAppContext) {
        use card::set_symbol::appearance::percent;
        let (view, cx, _dir) = workspace(&["Moon"], cx);
        let root = view.read_with(cx, |v, cx| v.root(cx));
        view.update_in(cx, |w, window, cx| w.open_path(root.join(crate::symbol_view::TAB_FILE), window, cx));
        draw(cx);
        let read = || card::project::load_set(&root).unwrap();
        click("symbol-local", cx);
        click("symbol-size-85", cx);
        click("symbol-smaller", cx);
        assert_eq!(percent(&read()), 100);
        assert!(set_symbol::resolved(&root, &read()).is_none());
        click("symbol-use", cx);
        let design = set_symbol::resolved(&root, &read()).unwrap();
        assert_eq!(percent(&read()), 80);
        click("symbol-larger", cx);
        assert_eq!(percent(&read()), 85);
        click("symbol-size-100", cx);
        assert_eq!(percent(&read()), 100);
        assert_eq!(set_symbol::resolved(&root, &read()), Some(design.clone()));
        click("symbol-size-75", cx);
        click("symbol-reset", cx);
        assert_eq!(percent(&read()), 100);
        assert!(set_symbol::resolved(&root, &read()).is_none());
        assert!(root.join(design).is_file());
    }

    #[gpui_kit::test]
    fn the_page_creates_previews_and_applies_without_replacing_the_original(cx: &mut TestAppContext) {
        let (view, cx, _dir) = workspace(&["Moon"], cx);
        let root = view.read_with(cx, |v, cx| v.root(cx));
        let first = set_symbol::design::seal("original", 0);
        set_symbol::install_default(&root, &first).unwrap();
        let path = root.join(crate::symbol_view::TAB_FILE);
        view.update_in(cx, |this, window, cx| this.open_path(path.clone(), window, cx));
        draw(cx);
        assert!(view.read_with(cx, |w, _| matches!(w.active_item(), Some(TabItem::SetSymbol(_)))));
        let active = || set_symbol::resolved(&root, &card::project::load_set(&root).unwrap()).unwrap();
        click("symbol-local", cx);
        assert_eq!(active(), TEMPLATE_SYMBOL);
        click("symbol-use", cx);
        assert!(active().ends_with("symbol (design 1).svg"));
        click("symbol-version symbol.svg", cx);
        click("symbol-use", cx);
        assert_eq!(active(), TEMPLATE_SYMBOL);
        assert_eq!(std::fs::read_to_string(root.join(TEMPLATE_SYMBOL)).unwrap(), first);
        assert!(!path.exists());
        assert_eq!(set_symbol::versions::list(&root).len(), 2);
    }
}
