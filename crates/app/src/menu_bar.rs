//! The menu bar the window draws on Windows and Linux, which have none of
//! their own (macOS shows [`crate::menus`] natively and draws nothing).
//! It is the same tree ([`crate::menus::tree`]) laid out as Windows apps
//! lay it out ([`layout`]): no application menu, so About goes last in
//! Help and Settings… and Exit last in File, and shortcuts read Ctrl+…
//! ([`shortcut`]). The title bar draws it (`workspace/menu_bar.rs`).

use gpui_kit::*;

use crate::commands::{Command, MenuBar, MenuState};
use crate::menus::{Entry, recent_sets, tree};
use crate::recent::RecentSets;
use crate::workspace::{OpenRecentSet, SwitchSet};

/// Whether the window draws the menu bar: everywhere but macOS (and in
/// tests, which run on macOS too), and on macOS in a screenshot run with
/// `MTG_SCREENSHOT_MENU_BAR=1`, to look at it without Windows or Linux.
pub fn shown() -> bool {
    #[cfg(feature = "screenshot")]
    {
        static FORCED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *FORCED.get_or_init(|| std::env::var_os("MTG_SCREENSHOT_MENU_BAR").is_some_and(|on| on == "1")) {
            return true;
        }
    }
    cfg!(any(not(target_os = "macos"), test))
}

/// The application menu's items, each with the menu it goes to and its
/// label there when not its own.
const MOVED: [(&str, MenuBar, Option<&str>); 3] = [
    ("App: Settings", MenuBar::File, None),
    ("App: Quit", MenuBar::File, Some("Exit")),
    ("App: About", MenuBar::Help, None),
];

/// A menu of the bar.
pub struct BarMenu {
    pub menu: MenuBar,
    pub items: Vec<Item>,
}

impl BarMenu {
    pub fn title(&self) -> &'static str {
        self.menu.title()
    }
}

/// Alt and this letter opens `menu`: its title's first, or for Play Mode
/// (Print has the P) its M; no two menus share one.
pub fn mnemonic(menu: MenuBar) -> char {
    match menu {
        MenuBar::Play => 'm',
        // File has the f.
        MenuBar::Decks => 'o',
        _ => menu.title().chars().next().unwrap_or_default().to_ascii_lowercase(),
    }
}

/// `menu`'s title split around its [`mnemonic`] letter, which the bar
/// underlines while Alt is down: (before, letter, after).
pub fn mnemonic_split(menu: MenuBar) -> (&'static str, &'static str, &'static str) {
    let title = menu.title();
    let letter = mnemonic(menu);
    let at = title.char_indices().find(|(_, c)| c.to_ascii_lowercase() == letter).map_or(0, |(ix, _)| ix);
    let end = at + title[at..].chars().next().map_or(0, char::len_utf8);
    (&title[..at], &title[at..end], &title[end..])
}

/// The menus [`layout`] gives for `state`, without their items (no
/// actions, no keymap lookups): all the title bar needs on every frame.
pub fn titles(state: &MenuState) -> Vec<MenuBar> {
    tree(state).into_iter().map(|(menu, _)| menu).filter(|menu| *menu != MenuBar::App).collect()
}

/// An item of a menu.
#[derive(Clone)]
pub enum Item {
    Action { label: String, shortcut: String, enabled: bool, hint: Option<&'static str>, action: BoxedAction },
    Separator,
    Submenu { label: String, items: Vec<Item> },
}

/// An item's action, cloned for each click.
pub struct BoxedAction(pub Box<dyn Action>);

impl Clone for BoxedAction {
    fn clone(&self) -> Self {
        BoxedAction(self.0.boxed_clone())
    }
}

/// The keys bound to `action` as Windows shows them ("Ctrl+Shift+P"), or
/// "" when none are.
pub fn shortcut(action: &dyn Action, cx: &App) -> String {
    crate::keys::first_binding(action, cx, crate::keys::keystroke_off_mac)
}

/// The menus for `state`, in the bar's order, with File ▸ Open Recent's
/// sets from `recent` and each item's keys from `shortcut`.
pub fn layout(state: &MenuState, recent: &RecentSets, shortcut: &dyn Fn(&dyn Action) -> String) -> Vec<BarMenu> {
    let mut menus = tree(state);
    let app = match menus.iter().position(|(menu, _)| *menu == MenuBar::App) {
        Some(ix) => menus.remove(ix).1,
        None => Vec::new(),
    };
    let mut bar: Vec<BarMenu> = menus
        .into_iter()
        .map(|(menu, entries)| BarMenu { menu, items: items(entries, state, recent, shortcut) })
        .collect();
    for (name, to, label) in MOVED {
        let command = app.iter().find_map(|entry| match entry {
            Entry::Command(command) if command.name == name => Some(*command),
            _ => None,
        });
        let (Some(command), Some(menu)) = (command, bar.iter_mut().find(|menu| menu.menu == to)) else { continue };
        let mut item = command_item(command, state, shortcut);
        if let (Some(label), Item::Action { label: of, .. }) = (label, &mut item) {
            *of = label.into();
        }
        menu.items.push(Item::Separator);
        menu.items.push(item);
    }
    bar
}

fn command_item(command: &Command, state: &MenuState, shortcut: &dyn Fn(&dyn Action) -> String) -> Item {
    let action = (command.action)();
    Item::Action {
        label: command.menu_label(state),
        shortcut: shortcut(action.as_ref()),
        enabled: command.menu_item_state(state) == Some(true),
        hint: command.ai_hint(state),
        action: BoxedAction(action),
    }
}

fn items(
    entries: Vec<Entry>,
    state: &MenuState,
    recent: &RecentSets,
    shortcut: &dyn Fn(&dyn Action) -> String,
) -> Vec<Item> {
    entries
        .into_iter()
        .map(|entry| match entry {
            Entry::Command(command) => command_item(command, state, shortcut),
            Entry::Separator => Item::Separator,
            Entry::Submenu(label, entries) => {
                Item::Submenu { label: label.into(), items: items(entries, state, recent, shortcut) }
            }
            Entry::OpenRecent => {
                let action = |label: String, action: Box<dyn Action>| Item::Action {
                    label,
                    shortcut: shortcut(action.as_ref()),
                    enabled: true,
                    hint: None,
                    action: BoxedAction(action),
                };
                let mut items: Vec<Item> = recent_sets(recent)
                    .into_iter()
                    .map(|(label, path)| action(label, Box::new(OpenRecentSet { path })))
                    .collect();
                if !items.is_empty() {
                    items.push(Item::Separator);
                }
                items.push(action("More…".into(), Box::new(SwitchSet)));
                Item::Submenu { label: "Open Recent".into(), items }
            }
        })
        .collect()
}

/// Roughly how wide the titles are drawn: whether they fit in `room`, or
/// the bar folds them into one ☰ button.
pub fn fits(menus: &[MenuBar], room: Pixels) -> bool {
    let width: f32 = menus.iter().map(|menu| menu.title().chars().count() as f32 * 7.5 + 18.).sum();
    px(width) <= room
}

/// The menus as text, one item a line, a grayed-out one in parentheses
/// and its keys after a tab: what the tests check.
#[cfg(test)]
pub fn dump(menus: &[BarMenu]) -> String {
    fn lines(items: &[Item], indent: &str, out: &mut String) {
        for item in items {
            match item {
                Item::Action { label, shortcut, enabled, .. } => {
                    let label = if *enabled { label.clone() } else { format!("({label})") };
                    let keys = if shortcut.is_empty() { String::new() } else { format!("\t{shortcut}") };
                    out.push_str(&format!("{indent}{label}{keys}\n"));
                }
                Item::Separator => out.push_str(&format!("{indent}---\n")),
                Item::Submenu { label, items: of } => {
                    out.push_str(&format!("{indent}{label} ▸\n"));
                    lines(of, &format!("{indent}  "), out);
                }
            }
        }
    }
    let mut out = String::new();
    for menu in menus {
        out.push_str(menu.title());
        out.push('\n');
        lines(&menu.items, "  ", &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::{dump, fits, layout, mnemonic, titles};
    use crate::commands::{CardFacts, MenuState, Scope};
    use crate::recent::RecentSets;

    fn card_tab() -> MenuState {
        MenuState {
            scope: Scope { card: true, ..Scope::default() },
            card: CardFacts::default(),
            ..MenuState::default()
        }
    }

    fn none(_: &dyn gpui_kit::Action) -> String {
        String::new()
    }

    /// The menu `title`'s lines in `dump`.
    fn menu(dump: &str, title: &str) -> String {
        let mut lines = dump.lines().skip_while(|line| *line != title);
        lines.next();
        lines.take_while(|line| line.starts_with(' ')).map(|line| format!("{}\n", line.trim_start())).collect()
    }

    #[test]
    fn the_app_menu_goes_to_file_and_help() {
        let bar = layout(&card_tab(), &RecentSets::default(), &none);
        let titles: Vec<&str> = bar.iter().map(|menu| menu.title()).collect();
        assert_eq!(titles, ["File", "Edit", "View", "Card", "Set", "Print", "GitHub", "Play Mode", "Window", "Help"]);
        let mnemonics: String = bar.iter().map(|menu| mnemonic(menu.menu)).collect();
        // Play Mode's M: Print has the P.
        assert_eq!(mnemonics, "fevcspgmwh");

        let dump = dump(&bar);
        assert!(menu(&dump, "File").ends_with("Close All\n---\nPrint…\n---\nSettings…\n---\nExit\n"), "{dump}");
        let about =
            format!("AI Prompts\nOpen Source Licenses…\n---\nAbout {}\n", crate::build_info::current().full_name());
        assert!(menu(&dump, "Help").ends_with(&about), "{dump}");
        assert!(!dump.contains("Quit"));
        // Play Mode is a menu of its own, as on macOS, and in no other.
        assert_eq!(menu(&dump, "Play Mode"), "Limited\nConstructed\n");
        assert_eq!(dump.matches("Play Mode").count(), 1, "{dump}");
        // Open Recent with no recent sets: More… alone.
        assert!(menu(&dump, "File").contains("Open Set Folder…\nOpen Recent ▸\nMore…\nOpen Sample Set\n"));
    }

    #[test]
    fn every_other_menu_is_the_mac_menu() {
        let state = card_tab();
        let mac = crate::menus::dump(&state);
        let bar = dump(&layout(&state, &RecentSets::default(), &none));
        for title in ["Edit", "View", "Card", "Set", "Print", "GitHub", "Play Mode", "Window"] {
            assert_eq!(menu(&bar, title), menu(&mac, title), "{title}");
        }
        // Without a card tab there is no Card menu, as on macOS.
        let other = layout(&MenuState::default(), &RecentSets::default(), &none);
        assert!(other.iter().all(|menu| menu.title() != "Card"));
    }

    #[gpui_kit::test]
    fn shortcuts_read_ctrl(cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::workspace::bind_keys(cx);
            let bar = layout(&card_tab(), &RecentSets::default(), &|action| super::shortcut(action, cx));
            let dump = dump(&bar);
            let file = menu(&dump, "File");
            assert!(
                file.starts_with("New Set…\tCtrl+Shift+N\nAdd Magic Set…\nNew Set from Sample…\nDuplicate Set…\n"),
                "{file}"
            );
            assert!(!file.contains("New Card"), "{file}");
            assert!(menu(&dump, "Set").starts_with("New Card\tCtrl+N\n---\n"), "{dump}");
            assert!(file.ends_with("Exit\tCtrl+Q\n"), "{file}");
            assert!(menu(&dump, "View").starts_with("Command Palette…\tCtrl+Shift+P\n"), "{dump}");
            assert_eq!(menu(&dump, "Play Mode"), "Limited\nConstructed\n");
            assert!(!dump.contains(['\u{2318}', '\u{21e7}']), "{dump}");
        });
    }

    #[test]
    fn the_underlined_letter_is_the_mnemonic() {
        use crate::commands::MenuBar;
        assert_eq!(super::mnemonic_split(MenuBar::File), ("", "F", "ile"));
        assert_eq!(super::mnemonic_split(MenuBar::Play), ("Play ", "M", "ode"));
        let mut letters: Vec<char> =
            MenuBar::ALL.iter().filter(|m| **m != MenuBar::App).map(|m| mnemonic(*m)).collect();
        letters.sort();
        letters.dedup();
        assert_eq!(letters.len(), MenuBar::ALL.len() - 1, "no two menus share a letter");
    }

    #[test]
    fn narrow_windows_fold_the_titles() {
        let bar = titles(&card_tab());
        assert!(fits(&bar, gpui_kit::px(600.)));
        assert!(!fits(&bar, gpui_kit::px(300.)));
    }

    #[test]
    fn titles_are_the_laid_out_menus() {
        let mut states = vec![card_tab(), MenuState::default()];
        let mut set = MenuState::default();
        set.scope.legacy_folders = true;
        states.push(set);
        for state in states {
            let laid_out: Vec<_> = layout(&state, &RecentSets::default(), &none).iter().map(|menu| menu.menu).collect();
            assert_eq!(titles(&state), laid_out);
        }
    }
}
