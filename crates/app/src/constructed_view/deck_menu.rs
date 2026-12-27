//! A collection's decks as a menu: a submenu for each folder of them, then
//! the decks, each chosen as it is (Copy to Deck ▸ on a deck's cards) or by
//! one of its sections (Add to Deck ▸ on an overview's).
use card::decks::Part;
use card::play::Library;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;
use std::rc::Rc;

/// The decks of the collection in `folder`, by key, with their names.
pub(crate) fn decks_of(library: &Library, folder: &str) -> Vec<(String, String)> {
    card::decks::stems(&library.collection_dir(folder))
        .into_iter()
        .map(|stem| {
            let key = card::play::deck_key(folder, &stem);
            let name = library.deck(&key).ok().map(|d| d.name).filter(|n| !n.trim().is_empty());
            let name = name.unwrap_or_else(|| card::decks::base_of(&stem).to_owned());
            (key, name)
        })
        .collect()
}

/// The folders directly in the folder `dir` that hold a deck of `decks` (by
/// key), at any depth, and the decks directly in it: the menu's rows.
pub(crate) fn menu_rows(decks: &[(String, String)], dir: &str) -> (Vec<String>, Vec<(String, String)>) {
    let (mut folders, mut here) = (Vec::new(), Vec::new());
    for (key, name) in decks {
        let own = card::play::split_key(key).map_or("", |(_, stem)| card::decks::dir_of(stem));
        if own == dir {
            here.push((key.clone(), name.clone()));
            continue;
        }
        let inside = if dir.is_empty() { Some(own) } else { own.strip_prefix(dir).and_then(|r| r.strip_prefix('/')) };
        if let Some(next) = inside.and_then(|rest| rest.split('/').next()) {
            let folder = card::decks::in_dir(dir, next);
            if !folders.contains(&folder) {
                folders.push(folder);
            }
        }
    }
    (folders, here)
}

/// What choosing a deck does: its key, and the section chosen.
type Choose<P> = Rc<dyn Fn(&str, P, &mut App)>;

/// Adds a deck to a menu, by its key and name.
type Row = Rc<dyn Fn(PopupMenu, String, String, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

/// The menu of the decks in the folder `dir`, `row` adding a deck's.
fn menu(
    menu: PopupMenu,
    decks: &Rc<Vec<(String, String)>>,
    dir: &str,
    row: &Row,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    if decks.is_empty() {
        return menu.item(PopupMenuItem::new("No decks in this collection yet").disabled(true));
    }
    let (folders, here) = menu_rows(decks, dir);
    let mut menu = menu;
    for folder in folders {
        let (decks, row) = (decks.clone(), row.clone());
        let label = format!("{}/", card::decks::base_of(&folder));
        menu = menu
            .submenu(label, window, cx, move |menu, window, cx| self::menu(menu, &decks, &folder, &row, window, cx));
    }
    here.into_iter().fold(menu, |menu, (deck, name)| row(menu, deck, name, window, cx))
}

/// Each deck an item.
pub(crate) fn of_decks(
    popup: PopupMenu,
    decks: Vec<(String, String)>,
    choose: Choose<()>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    menu(
        popup,
        &Rc::new(decks),
        "",
        &(Rc::new(move |menu: PopupMenu, deck: String, name, _: &mut Window, _: &mut Context<PopupMenu>| {
            let choose = choose.clone();
            menu.item(PopupMenuItem::new(name).on_click(move |_, _, cx| choose(&deck, (), cx)))
        }) as _),
        window,
        cx,
    )
}

/// Each deck a submenu of its sections.
pub(crate) fn of_sections(
    popup: PopupMenu,
    decks: Vec<(String, String)>,
    choose: Choose<Part>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    menu(
        popup,
        &Rc::new(decks),
        "",
        &(Rc::new(
            move |menu: PopupMenu, deck: String, name: String, window: &mut Window, cx: &mut Context<PopupMenu>| {
                let choose = choose.clone();
                menu.submenu(name, window, cx, move |menu, _, _| {
                    Part::ALL.into_iter().fold(menu, |menu, part| {
                        let (choose, deck) = (choose.clone(), deck.clone());
                        menu.item(PopupMenuItem::new(part.title()).on_click(move |_, _, cx| choose(&deck, part, cx)))
                    })
                })
            },
        ) as _),
        window,
        cx,
    )
}
