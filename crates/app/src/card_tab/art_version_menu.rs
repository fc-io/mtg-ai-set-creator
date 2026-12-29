//! An art version's right-click menu in the sidebar: Open (the image in a
//! tab), Show in Finder (Explorer, File Manager) and Move to Archive…,
//! which asks the same question under the tiles as the tile's ×.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;

use super::CardTab;
use super::sidebar::CardCommand;

/// The items for version `number`, the image at `path` in the project.
pub(super) fn version_menu(menu: PopupMenu, tab: &WeakEntity<CardTab>, number: u32, path: &str) -> PopupMenu {
    let item = |label: &'static str, act: fn(&mut CardTab, u32, String, &mut Context<CardTab>)| {
        let (tab, path) = (tab.clone(), path.to_string());
        PopupMenuItem::new(label).on_click(move |_, _, cx| {
            tab.update(cx, |tab, cx| act(tab, number, path.clone(), cx)).ok();
        })
    };
    menu.item(item("Open", |tab, _, path, cx| {
        let file = tab.project.read(cx).root.join(path);
        cx.emit(CardCommand::Open(file));
    }))
    .item(item(crate::reveal::FILE_LABEL, |_, _, path, cx| cx.emit(CardCommand::RevealFile(path))))
    .item(PopupMenuItem::separator())
    .item(item("Move to Archive…", |tab, number, path, cx| {
        tab.ask_delete(path, format!("v{number}").into(), cx);
    }))
}
