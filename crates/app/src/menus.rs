//! The menu bar, built from [`crate::commands::COMMANDS`]: every command
//! with a [`MenuSpot`] is an item of its menu, in its order
//! ([`tree`]); those with a submenu ([`MenuSpot::submenu`], View ▸
//! Editor Layout, Card ▸ Suggest) go in it, where its first item would.
//! File ▸ Open Recent, the one item that isn't a command, lists the
//! recent sets ([`crate::recent`]), so the menus are set again
//! ([`refresh`]) whenever that list changes.

use gpui_kit::*;

use crate::commands::{COMMANDS, Command, MenuBar, MenuSpot};
use crate::recent::RecentSets;
use crate::workspace::{OpenRecentSet, SwitchSet};

/// File ▸ Open Recent goes here among File's items (after Open Set
/// Folder…, 30).
const OPEN_RECENT: (MenuBar, u16) = (MenuBar::File, 35);

/// An item of the generated menus.
#[derive(Clone)]
pub enum Entry {
    Command(&'static Command),
    /// File ▸ Open Recent.
    OpenRecent,
    Separator,
    /// A submenu of commands, such as View ▸ Editor Layout.
    Submenu(&'static str, Vec<Entry>),
}

/// The menus as [`COMMANDS`] place them, in [`MenuBar::ALL`] order,
/// leaving out menus with no items.
pub fn tree() -> Vec<(MenuBar, Vec<Entry>)> {
    MenuBar::ALL
        .into_iter()
        .filter_map(|menu| {
            // (order, separated, entry)
            let mut items: Vec<(u16, bool, Entry)> = COMMANDS
                .iter()
                .filter_map(|command| {
                    let MenuSpot { menu: of, order, separated, .. } = command.menu?;
                    (of == menu).then_some((order, separated, Entry::Command(command)))
                })
                .collect();
            if OPEN_RECENT.0 == menu {
                items.push((OPEN_RECENT.1, false, Entry::OpenRecent));
            }
            items.sort_by_key(|(order, ..)| *order);
            let mut entries: Vec<Entry> = Vec::new();
            for (order_ix, (_, separated, entry)) in items.into_iter().enumerate() {
                let submenu = match entry {
                    Entry::Command(command) => command.menu.and_then(|spot| spot.submenu),
                    _ => None,
                };
                let open = submenu.and_then(|name| {
                    entries.iter_mut().find_map(|entry| match entry {
                        Entry::Submenu(of, items) if *of == name => Some(items),
                        _ => None,
                    })
                });
                match (submenu, open) {
                    (Some(_), Some(items)) => {
                        if separated {
                            items.push(Entry::Separator);
                        }
                        items.push(entry);
                    }
                    (submenu, _) => {
                        if separated && order_ix > 0 {
                            entries.push(Entry::Separator);
                        }
                        entries.push(match submenu {
                            Some(name) => Entry::Submenu(name, vec![entry]),
                            None => entry,
                        });
                    }
                }
            }
            (!entries.is_empty()).then_some((menu, entries))
        })
        .collect()
}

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

fn menu_items(entries: Vec<Entry>, recent: &RecentSets) -> Vec<MenuItem> {
    entries
        .into_iter()
        .map(|entry| match entry {
            Entry::Command(command) => MenuItem::Action {
                name: command.menu_label().into(),
                action: (command.action)(),
                os_action: command.menu.and_then(|spot| spot.os_action),
                checked: false,
                disabled: false,
            },
            Entry::OpenRecent => MenuItem::submenu(open_recent(recent)),
            Entry::Separator => MenuItem::separator(),
            Entry::Submenu(name, entries) => {
                MenuItem::submenu(Menu { name: name.into(), items: menu_items(entries, recent), disabled: false })
            }
        })
        .collect()
}

fn menus(recent: &RecentSets) -> Vec<Menu> {
    tree()
        .into_iter()
        .map(|(menu, entries)| Menu { name: menu.title().into(), items: menu_items(entries, recent), disabled: false })
        .collect()
}

/// The menus as text, one item a line: what a test checks, since the
/// menu bar can't be captured offscreen.
#[cfg(test)]
pub fn dump() -> String {
    let mut out = String::new();
    for (menu, entries) in tree() {
        out.push_str(menu.title());
        out.push('\n');
        dump_entries(&entries, "  ", &mut out);
    }
    out
}

#[cfg(test)]
fn dump_entries(entries: &[Entry], indent: &str, out: &mut String) {
    for entry in entries {
        match entry {
            Entry::Command(command) => out.push_str(&format!("{indent}{}\n", command.menu_label())),
            Entry::OpenRecent => out.push_str(&format!("{indent}Open Recent ▸\n")),
            Entry::Separator => out.push_str(&format!("{indent}---\n")),
            Entry::Submenu(name, entries) => {
                out.push_str(&format!("{indent}{name} ▸\n"));
                dump_entries(entries, &format!("{indent}  "), out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, dump, tree};
    use crate::commands::COMMANDS;

    /// The menu bar, Mac-style: File short, and Set, Print, Card and
    /// GitHub menus of their own.
    const MENUS: &str = "\
MTG AI Set Creator
  Settings…
  ---
  Quit MTG AI Set Creator
File
  New Card
  New Set…
  New Set from Sample…
  ---
  Open Set Folder…
  Open Recent ▸
  Open Sample Set
  Reset Sample Set…
  Switch Set…
  Go to File or Card…
  ---
  Close Tab
  Close All
Edit
  Undo
  Redo
  ---
  Cut
  Copy
  Paste
  Select All
View
  Command Palette…
  ---
  Toggle Project Panel
  Focus Project Panel
  Toggle Agent Panel
  ---
  Filters…
  Clear Filters
  ---
  Toggle Preview / TOML
  Toggle Card Sidebar
  Zoom In
  Zoom Out
  Actual Size
  ---
  Next Tab
  Previous Tab
  Focus Agent
  ---
  Editor Layout ▸
    Split Up
    Split Down
    Split Left
    Split Right
    Close Pane
    ---
    Move Tab to Next Pane
Card
  Duplicate
  Rename File…
  Move to Archive
  Export as PNG
  ---
  Show Back / Front Side
  Rotate Card Clockwise
  Rotate Card Counterclockwise
  ---
  Generate Art
  Add Art Version
  ---
  Suggest ▸
    Text for Missing Fields
    ---
    Name
    Type Line
    Rules Text
    Flavor Text
    Rarity
    Mana Cost
    Power/Toughness
    Loyalty
    Defense
Set
  Set Overview
  ---
  Generate Art for Cards Without Art…
  ---
  Copy Default Card Template into Set
  Rename Folders to card/ and card art/
  ---
  History…
  Archive…
Print
  New Print Run…
  New Boosters…
  Open Print Run or Boosters
  ---
  Print…
  ---
  Export to Cockatrice
  Export Card Images
GitHub
  Sign In…
  Sign Out
  ---
  Open from GitHub…
  Share on GitHub…
  Invite People…
  ---
  Sync Now
  Resolve Changes…
Window
  Minimize
  Zoom
  ---
  Bring All to Front
Help
  MTG AI Set Creator Help
  Keyboard Shortcuts
";

    #[test]
    fn menus_keep_their_items_and_order() {
        let dump = dump();
        println!("{dump}");
        assert_eq!(dump, MENUS.replace("MTG AI Set Creator", crate::APP_NAME));
    }

    #[test]
    fn every_menu_command_is_in_its_menu_once_in_order() {
        let tree = tree();
        fn flat(entries: &[Entry]) -> Vec<&Entry> {
            entries
                .iter()
                .flat_map(|entry| match entry {
                    Entry::Submenu(_, items) => flat(items),
                    entry => vec![entry],
                })
                .collect()
        }
        for command in COMMANDS {
            let Some(spot) = command.menu else { continue };
            let (_, entries) = tree.iter().find(|(menu, _)| *menu == spot.menu).expect(command.name);
            let found = flat(entries)
                .into_iter()
                .filter(|entry| matches!(entry, Entry::Command(c) if std::ptr::eq(*c, command)))
                .count();
            assert_eq!(found, 1, "{}", command.name);
        }
        for (menu, entries) in &tree {
            let orders: Vec<u16> = flat(entries)
                .into_iter()
                .filter_map(|entry| match entry {
                    Entry::Command(command) => command.menu.map(|spot| spot.order),
                    _ => None,
                })
                .collect();
            assert!(orders.windows(2).all(|pair| pair[0] < pair[1]), "{menu:?}: {orders:?}, orders must differ");
            assert!(!matches!(entries.first(), Some(Entry::Separator)));
        }
    }
}
