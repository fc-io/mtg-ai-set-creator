//! The menu bar. File ▸ Open Recent lists the recent sets
//! ([`crate::recent`]), so the menus are set again ([`refresh`]) whenever
//! that list changes.

use gpui_kit::*;

use crate::recent::RecentSets;
use crate::workspace::{
    ActivateNextTab, ActivatePreviousTab, CloseActiveTab, EjectTemplate, ExportCardImages, ExportCockatrice, FlipCard,
    FocusAgent, GenerateMissingArt, GoToFile, NewCard, NewSet, OpenArchive, OpenFolder, OpenHistory, OpenPickOrder,
    OpenRecentSet, OpenSettings, Print, Quit, ResetZoom, SwitchSet, ToggleCardSidebar, ToggleCardView,
    ToggleCommandPalette, ToggleLeftDock, ToggleRightDock, ZoomIn, ZoomOut,
};

/// Sets the menus again, with the recent sets as they are on disk.
pub fn refresh(cx: &mut App) {
    cx.set_menus(menus(&RecentSets::load()));
}

fn open_recent(recent: &RecentSets) -> Menu {
    let mut items: Vec<MenuItem> = recent
        .sets
        .iter()
        .filter(|set| set.exists())
        .take(10)
        .map(|set| {
            let name = if set.name.is_empty() {
                set.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
            } else {
                set.name.clone()
            };
            let label = if set.code.is_empty() { name } else { format!("{name} ({})", set.code) };
            MenuItem::action(label, OpenRecentSet { path: set.path.clone() })
        })
        .collect();
    if !items.is_empty() {
        items.push(MenuItem::separator());
    }
    items.push(MenuItem::action("More…", SwitchSet));
    Menu { name: "Open Recent".into(), items, disabled: false }
}

fn menus(recent: &RecentSets) -> Vec<Menu> {
    vec![
        Menu {
            name: crate::APP_NAME.into(),
            items: vec![
                MenuItem::action("Settings…", OpenSettings),
                MenuItem::separator(),
                MenuItem::action(format!("Quit {}", crate::APP_NAME), Quit),
            ],
            disabled: false,
        },
        Menu {
            name: "File".into(),
            items: vec![
                MenuItem::action("New Card", NewCard),
                MenuItem::action("New Set…", NewSet),
                MenuItem::action("Open Set Folder…", OpenFolder),
                MenuItem::submenu(open_recent(recent)),
                MenuItem::action("Switch Set…", SwitchSet),
                MenuItem::action("Go to File or Card…", GoToFile),
                MenuItem::action("Copy Default Card Template into Set", EjectTemplate),
                MenuItem::separator(),
                MenuItem::action("Export to Cockatrice", ExportCockatrice),
                MenuItem::action("Export Card Images", ExportCardImages),
                MenuItem::separator(),
                MenuItem::action("Pick Order", OpenPickOrder),
                MenuItem::action("Print…", Print),
                MenuItem::separator(),
                MenuItem::action("Generate Art for Cards Without Art…", GenerateMissingArt),
                MenuItem::separator(),
                MenuItem::action("History…", OpenHistory),
                MenuItem::action("Archive…", OpenArchive),
                MenuItem::separator(),
                MenuItem::action("Close Tab", CloseActiveTab),
            ],
            disabled: false,
        },
        Menu {
            name: "View".into(),
            items: vec![
                MenuItem::action("Command Palette…", ToggleCommandPalette),
                MenuItem::separator(),
                MenuItem::action("Toggle Project Panel", ToggleLeftDock),
                MenuItem::action("Toggle Agent Panel", ToggleRightDock),
                MenuItem::action("Toggle Preview / TOML", ToggleCardView),
                MenuItem::action("Toggle Card Sidebar", ToggleCardSidebar),
                MenuItem::action("Flip Card", FlipCard),
                MenuItem::action("Zoom In", ZoomIn),
                MenuItem::action("Zoom Out", ZoomOut),
                MenuItem::action("Actual Size", ResetZoom),
                MenuItem::separator(),
                MenuItem::action("Next Tab", ActivateNextTab),
                MenuItem::action("Previous Tab", ActivatePreviousTab),
                MenuItem::action("Focus Agent", FocusAgent),
            ],
            disabled: false,
        },
    ]
}
