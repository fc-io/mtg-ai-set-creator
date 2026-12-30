//! A card's right-click menu in Cards' grid: Open, Open in New
//! Tab, Duplicate, Rename…, Flag for Review… (or Clear Flag), Export as PNG and Move to Archive (the card with its art
//! and part overrides, after asking). The workspace carries each out
//! ([`OverviewEvent::Card`]) with the same code as the file tree's menu.

use std::path::PathBuf;

use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::*;

use super::CardsView;
use crate::set_overview::OverviewEvent;

/// What a card's menu asks the workspace for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardAction {
    /// Show its tab, wherever it is open, else open one.
    Open,
    /// A tab of its own in the background (Cards stays in front),
    /// in the active pane even when another pane shows it; a split beside
    /// the active pane when that pane already does.
    OpenInNewTab,
    Duplicate,
    Rename,
    /// Flag it for review (a flagged card: open its Review view).
    Flag,
    ClearFlag,
    ExportImage,
    /// To the archive with its art versions and part overrides.
    Archive,
}

/// The menu's items for a card, flagged or not: label and action; `None`
/// for a separator.
pub(super) fn items(flagged: bool) -> Vec<Option<(&'static str, CardAction)>> {
    let mut items = vec![
        Some(("Open", CardAction::Open)),
        Some(("Open in New Tab", CardAction::OpenInNewTab)),
        None,
        Some(("Duplicate", CardAction::Duplicate)),
        Some(("Rename…", CardAction::Rename)),
        Some(("Export as PNG", CardAction::ExportImage)),
        None,
    ];
    if flagged {
        items.push(Some(("Clear Flag", CardAction::ClearFlag)));
    } else {
        items.push(Some(("Flag for Review…", CardAction::Flag)));
    }
    items.push(None);
    items.push(Some(("Move to Archive…", CardAction::Archive)));
    items
}

impl CardsView {
    /// `el` (a card in the grid) with its right-click menu.
    pub(super) fn card_menu(
        &self,
        el: Stateful<Div>,
        path: PathBuf,
        flagged: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        let root = self.root.clone();
        el.context_menu(move |mut menu, _, _| {
            let protected = card::magic_set::managed::is_original(&root);
            for item in items(flagged) {
                if protected
                    && !matches!(item, Some((_, CardAction::Open | CardAction::OpenInNewTab | CardAction::ExportImage)))
                {
                    continue;
                }
                menu = match item {
                    None => menu.item(PopupMenuItem::separator()),
                    Some((label, action)) => {
                        let (this, path) = (this.clone(), path.clone());
                        menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                            this.update(cx, |_, cx| cx.emit(OverviewEvent::Card(action, path.clone()))).ok();
                        }))
                    }
                };
            }
            menu
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{CardAction, items};

    #[test]
    fn the_menu_offers_what_the_tree_does_and_open_in_new_tab() {
        let labels = |flagged| items(flagged).into_iter().flatten().map(|(label, _)| label).collect::<Vec<_>>();
        assert_eq!(
            labels(false),
            [
                "Open",
                "Open in New Tab",
                "Duplicate",
                "Rename…",
                "Export as PNG",
                "Flag for Review…",
                "Move to Archive…"
            ]
        );
        assert!(labels(true).contains(&"Clear Flag"));
        assert!(!labels(true).iter().any(|label| label.contains("Note")), "notes are comments now");
        assert_eq!(items(false).last().unwrap().unwrap().1, CardAction::Archive);
    }
}
