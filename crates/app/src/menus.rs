//! The menu bar, built from [`crate::commands::COMMANDS`]: every command
//! with a [`MenuSpot`] is an item of its menu, in its order
//! ([`tree`]); those with a submenu ([`MenuSpot::submenu`], View ▸
//! Editor Layout, Card ▸ Suggest) go in it, where its first item would.
//! File ▸ Open Recent, the one item that isn't a command, lists the
//! recent sets ([`crate::recent`]), so the menus are set again
//! ([`refresh`]) whenever that list changes.
//!
//! Which items show and which are grayed out follow the active window
//! ([`MenuState`], `Command::shown_if`/`enabled_if`): its workspace sends
//! its state each time it draws ([`update`]), and the menus are built
//! again, a moment later, only when that state changed.

use std::time::Duration;

use gpui_kit::*;

use crate::commands::{COMMANDS, Command, MenuBar, MenuSpot, MenuState};
use crate::recent::RecentSets;
use crate::workspace::WorkspaceKind;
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

/// The menus as [`COMMANDS`] place them for `state`, in [`MenuBar::ALL`]
/// order, leaving out hidden items, context menus that don't apply and
/// menus with no items. A hidden item's separator goes to the next one
/// shown.
pub fn tree(state: &MenuState) -> Vec<(MenuBar, Vec<Entry>)> {
    MenuBar::ALL
        .into_iter()
        .filter(|menu| menu.context(state))
        .filter_map(|menu| {
            // (order, separated, entry)
            let mut items: Vec<(u16, bool, Entry)> = COMMANDS
                .iter()
                .filter_map(|command| {
                    let MenuSpot { menu: of, order, separated, .. } = command.menu?;
                    (of == menu).then_some((order, separated, Entry::Command(command)))
                })
                .collect();
            if OPEN_RECENT.0 == menu && state.kind() == WorkspaceKind::Set {
                items.push((OPEN_RECENT.1, false, Entry::OpenRecent));
            }
            items.sort_by_key(|(order, ..)| *order);
            let mut carried = false;
            let items: Vec<(u16, bool, Entry)> = items
                .into_iter()
                .filter_map(|(order, separated, entry)| {
                    let shown = match &entry {
                        Entry::Command(command) => command.menu_item_state(state).is_some(),
                        _ => true,
                    };
                    if !shown {
                        carried |= separated;
                        return None;
                    }
                    // Taken either way: an item with its own separator
                    // uses up a hidden item's too.
                    let hidden = std::mem::take(&mut carried);
                    let separated = separated || hidden;
                    Some((order, separated, entry))
                })
                .collect();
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

/// The state the menus were last built for, and the rebuild waiting.
#[derive(Default)]
struct Built {
    state: MenuState,
    pending: Option<Task<()>>,
}

impl Global for Built {}

/// How long the menus wait for the state to settle before they're built.
const SETTLE: Duration = Duration::from_millis(60);

/// The active window's state: the menus are built again for it, once it
/// settles, if it changed.
pub fn update(state: MenuState, cx: &mut App) {
    let built = cx.default_global::<Built>();
    if built.state == state {
        return;
    }
    built.state = state;
    if built.pending.is_some() {
        return;
    }
    let pending = cx.spawn(async move |cx| {
        cx.background_executor().timer(SETTLE).await;
        cx.update(|cx| {
            cx.default_global::<Built>().pending = None;
            refresh(cx);
        });
    });
    cx.default_global::<Built>().pending = Some(pending);
}

/// Sets the menus again, for the last state and with the recent sets as
/// they are on disk.
pub fn refresh(cx: &mut App) {
    let state = cx.default_global::<Built>().state.clone();
    cx.set_menus(menus(&RecentSets::load(), &state));
}

/// File ▸ Open Recent's sets: each one's label and folder.
pub fn recent_sets(recent: &RecentSets) -> Vec<(String, std::path::PathBuf)> {
    recent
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
            (label, set.path.clone())
        })
        .collect()
}

fn open_recent(recent: &RecentSets) -> Menu {
    let mut items: Vec<MenuItem> =
        recent_sets(recent).into_iter().map(|(label, path)| MenuItem::action(label, OpenRecentSet { path })).collect();
    if !items.is_empty() {
        items.push(MenuItem::separator());
    }
    items.push(MenuItem::action("More…", SwitchSet));
    Menu { name: "Open Recent".into(), items, disabled: false }
}

fn menu_items(entries: Vec<Entry>, recent: &RecentSets, state: &MenuState) -> Vec<MenuItem> {
    entries
        .into_iter()
        .map(|entry| match entry {
            Entry::Command(command) => MenuItem::Action {
                name: command.menu_label(state).into(),
                action: (command.action)(),
                os_action: command.menu.and_then(|spot| spot.os_action),
                checked: false,
                disabled: command.menu_item_state(state) != Some(true),
            },
            Entry::OpenRecent => MenuItem::submenu(open_recent(recent)),
            Entry::Separator => MenuItem::separator(),
            Entry::Submenu(name, entries) => MenuItem::submenu(Menu {
                name: name.into(),
                items: menu_items(entries, recent, state),
                disabled: false,
            }),
        })
        .collect()
}

fn menus(recent: &RecentSets, state: &MenuState) -> Vec<Menu> {
    if let Some(fullscreen) = state.draft_fullscreen {
        return crate::workspace::draft_menus(fullscreen);
    }
    tree(state)
        .into_iter()
        .map(|(menu, entries)| Menu {
            name: menu.title().into(),
            items: menu_items(entries, recent, state),
            disabled: false,
        })
        .collect()
}

/// The menus for `state` as text, one item a line, a grayed-out one in
/// parentheses: what a test checks, since the menu bar can't be captured
/// offscreen.
#[cfg(test)]
pub fn dump(state: &MenuState) -> String {
    let mut out = String::new();
    for (menu, entries) in tree(state) {
        out.push_str(menu.title());
        out.push('\n');
        dump_entries(&entries, state, "  ", &mut out);
    }
    out
}

#[cfg(test)]
fn dump_entries(entries: &[Entry], state: &MenuState, indent: &str, out: &mut String) {
    for entry in entries {
        match entry {
            Entry::Command(command) => {
                let label = command.menu_label(state);
                match command.menu_item_state(state) {
                    Some(true) => out.push_str(&format!("{indent}{label}\n")),
                    _ => out.push_str(&format!("{indent}({label})\n")),
                }
            }
            Entry::OpenRecent => out.push_str(&format!("{indent}Open Recent ▸\n")),
            Entry::Separator => out.push_str(&format!("{indent}---\n")),
            Entry::Submenu(name, entries) => {
                out.push_str(&format!("{indent}{name} ▸\n"));
                dump_entries(entries, state, &format!("{indent}  "), out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, dump, tree};
    use crate::commands::{COMMANDS, CardFacts, MenuState, Scope};

    /// A card tab on a single-faced creature with nothing missing, signed
    /// out, the set not shared, with print runs.
    fn creature_tab() -> MenuState {
        let mut fresh = [true; card::fresh::FreshField::ALL.len()];
        fresh[7] = false; // loyalty
        fresh[8] = false; // defense
        fresh[9] = false; // custom counter
        MenuState {
            scope: Scope { card: true, ..Scope::default() },
            card: CardFacts { fresh, ..CardFacts::default() },
            has_runs: true,
            language: Some("Swedish".into()),
            ..MenuState::default()
        }
    }

    /// The menu bar, Mac-style: File short (Print… last, as on macOS),
    /// and Set, Print, Card and GitHub menus of their own; for
    /// [`creature_tab`].
    const MENUS: &str = "\
Card Set Creator
  About Card Set Creator (with AI integration)
  ---
  Settings…
  ---
  Quit Card Set Creator (with AI integration)
File
  New Set…
  Add Magic Set…
  New Set from Sample…
  Duplicate Set…
  ---
  Open Set Folder…
  Open Recent ▸
  Open Sample Set
  Switch Set…
  Go to File…
  ---
  Import ▸
    Magic Set Editor Set (.mse-set)…
  Export ▸
    Magic Set Editor Set (.mse-set)…
  ---
  Close Tab
  Reopen Closed Tab
  Close All
  ---
  Print…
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
  Cards Overview
  Creature Overview
  Mana Cost Overview
  Issues
  Set News
  ---
  Filters…
  Clear Filters
  Show Flagged Cards
  Show Card Names in English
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
  Flag for Review…
  (Clear Flag)
  ---
  (Show Back Side)
  Rotate Card Clockwise
  Rotate Card Counterclockwise
  ---
  Generate Art
  Add Art Version
  ---
  Suggest ▸
    (Text for Missing Fields)
    ---
    Name
    Type Line
    Rules Text
    Flavor Text
    Rarity
    Mana Cost
    Power/Toughness
    (Loyalty)
    (Defense)
    (Counter)
  ---
  Balance Check
Set
  New Card
  ---
  Set Overview
  Edit Goals
  ---
  New Lore Page…
  New Creature Type…
  Draft Lore from the Cards (Agent)
  ---
  Create New Art Style…
  Art ▸
    Write an Art Style from the Lore (Agent)
    Generate Art for Cards Without Art…
    Draw All Art in a Style…
  ---
  Keywords…
  New Keyword…
  New Card Type…
  ---
  Copy Default Card Template into Set
  Copy Default Art Styles into Set
  ---
  History…
  Archive…
Print
  New Print Run…
  New Boosters…
  Open Print Run or Boosters
  ---
  Export to Cockatrice
  Export Card Images
GitHub
  Sign In…
  ---
  Open from GitHub…
  Share on GitHub…
  ---
  Show Set Folder in Finder
  Copy Set Folder Path
Play Mode
  Play Mode…
  ---
  Limited
  Constructed
Window
  Minimize
  Zoom
  ---
  Bring All to Front
Help
  Card Set Creator (with AI integration) Help
  Keyboard Shortcuts
  ---
  Set Up AI…
  Set Up GitHub…
  ---
  AI Prompts
  Open Source Licenses…
";

    #[test]
    fn menus_keep_their_items_and_order() {
        let dump = dump(&creature_tab());
        println!("{dump}");
        assert!(MENUS.contains(crate::APP_NAME));
        // The app menu and its items name this build: "(Dev, …)" under
        // `cargo test`, the release's name in a tagged build.
        let info = crate::build_info::current();
        let menus = MENUS
            .replacen("Card Set Creator\n", &format!("{}\n", info.display_name()), 1)
            .replace(crate::APP_NAME, info.full_name())
            .replace("Show Set Folder in Finder", crate::workspace::REVEAL_LABEL);
        assert_eq!(dump, menus);
        // A flag's note is the first comment of the thread: no Edit Note.
        assert!(!dump.contains("Note"), "{dump}");
    }

    /// The menu `title`'s lines in `dump`.
    fn menu(dump: &str, title: &str) -> String {
        let mut lines = dump.lines().skip_while(|line| *line != title);
        lines.next();
        lines.take_while(|line| line.starts_with(' ')).map(|line| format!("{}\n", line.trim())).collect()
    }

    /// Play Mode has a menu of its own: plain Play Mode (its start
    /// screen), then Limited and Constructed, which skip it; the app menu
    /// has none of them. Play Mode's own window has the two modes too.
    #[test]
    fn play_mode_has_a_menu_of_its_own() {
        use crate::workspace::{OpenDrafts, OpenPlayConstructed, OpenPlayLimited};
        let state = creature_tab();
        let dump = dump(&state);
        assert_eq!(menu(&dump, "Play Mode"), "Play Mode…\n---\nLimited\nConstructed\n");
        assert!(!menu(&dump, crate::build_info::current().display_name()).contains("Play Mode"), "{dump}");
        let titles: Vec<&str> = tree(&state).iter().map(|(menu, _)| menu.title()).collect();
        assert_eq!(&titles[titles.len() - 4..], ["GitHub", "Play Mode", "Window", "Help"]);
        let (_, entries) = tree(&state).into_iter().find(|(menu, _)| menu.title() == "Play Mode").unwrap();
        let actions: Vec<Box<dyn gpui_kit::Action>> = entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Command(command) => Some((command.action)()),
                _ => None,
            })
            .collect();
        assert!(actions[0].partial_eq(&OpenDrafts));
        assert!(actions[1].partial_eq(&OpenPlayLimited));
        assert!(actions[2].partial_eq(&OpenPlayConstructed));

        for fullscreen in [false, true] {
            let menus = crate::workspace::draft_menus(fullscreen);
            let names: Vec<&str> = menus.iter().map(|menu| menu.name.as_ref()).collect();
            assert_eq!(names[names.len() - 3..], ["Play Mode", "Window", "Help"]);
            let play = menus.iter().find(|menu| menu.name.as_ref() == "Play Mode").unwrap();
            let items: Vec<_> = play
                .items
                .iter()
                .map(|item| match item {
                    gpui_kit::MenuItem::Action { name, action, .. } => (name.to_string(), action.boxed_clone()),
                    _ => panic!("only actions"),
                })
                .collect();
            assert_eq!(items.len(), 2);
            assert!(items[0].0 == "Limited" && items[0].1.partial_eq(&OpenPlayLimited));
            assert!(items[1].0 == "Constructed" && items[1].1.partial_eq(&OpenPlayConstructed));
        }
    }

    #[test]
    fn the_card_menu_shows_only_on_a_card_tab() {
        let card = dump(&creature_tab());
        assert!(card.contains("\nCard\n"));
        let other = MenuState { scope: Scope::default(), card: CardFacts::default(), ..creature_tab() };
        let other = dump(&other);
        assert!(!other.contains("\nCard\n"), "{other}");
        // The View menu's card items stay, grayed out.
        let view = menu(&other, "View");
        for item in ["(Toggle Preview / TOML)", "(Toggle Card Sidebar)"] {
            assert!(view.contains(item), "{item} in {view}");
        }
        // The zoom is the window's: on every tab.
        assert!(view.contains("\nZoom In\n"), "{view}");
        assert!(menu(&card, "View").contains("\nToggle Preview / TOML\n"));
    }

    #[test]
    fn card_names_switch_between_the_sets_language_and_english() {
        // A set in Swedish, names in Swedish: the way to English.
        let view = menu(&dump(&creature_tab()), "View");
        assert!(view.contains("\nShow Card Names in English\n") && !view.contains("in Swedish"), "{view}");
        // Names in English: the way back, named for the set's language.
        let view = menu(&dump(&MenuState { names_in_english: true, ..creature_tab() }), "View");
        assert!(view.contains("\nShow Card Names in Swedish\n") && !view.contains("in English"), "{view}");
        // A set in English: nothing to switch.
        let view = menu(&dump(&MenuState { language: None, ..creature_tab() }), "View");
        assert!(!view.contains("Card Names"), "{view}");
    }

    #[test]
    fn card_items_follow_the_card() {
        let mut state = creature_tab();
        state.card.has_back = true;
        state.card.missing_fields = true;
        state.card.fresh = [true, true, true, true, true, true, false, true, false, false];
        let card = menu(&dump(&state), "Card");
        assert!(card.contains("\nShow Back Side\n"), "{card}");
        assert!(card.contains("\nText for Missing Fields\n"));
        assert!(card.contains("(Power/Toughness)\nLoyalty\n(Defense)\n(Counter)\n"), "{card}");
        state.card.shows_back = true;
        assert!(menu(&dump(&state), "Card").contains("\nShow Front Side\n"));
        // Both sides fit: both → the front only → the back only → both.
        state.card.both_fit = true;
        assert!(menu(&dump(&state), "Card").contains("\nShow Both Sides\n"));
        state.card.shows_both = true;
        assert!(menu(&dump(&state), "Card").contains("\nShow Front Side Only\n"));
        state.card.shows_both = false;
        state.card.shows_back = false;
        assert!(menu(&dump(&state), "Card").contains("\nShow Back Side\n"));
    }

    #[test]
    fn github_shows_only_what_applies() {
        // The set's folder, last whatever else shows.
        let folder = format!("---\n{}\nCopy Set Folder Path\n", crate::workspace::REVEAL_LABEL);
        let signed_out = menu(&dump(&creature_tab()), "GitHub");
        assert_eq!(signed_out, format!("Sign In…\n---\nOpen from GitHub…\nShare on GitHub…\n{folder}"));

        let signed_in = MenuState { github_user: Some("fclawbot".into()), ..creature_tab() };
        let github = menu(&dump(&signed_in), "GitHub");
        assert_eq!(github, format!("Sign Out (fclawbot)\n---\nOpen from GitHub…\nShare on GitHub…\n{folder}"));
        // Before the name is looked up.
        let unnamed = MenuState { github_user: Some(String::new()), ..creature_tab() };
        assert!(menu(&dump(&unnamed), "GitHub").starts_with("Sign Out\n"));

        let shared = MenuState { remote: Some("https://github.com/fc-io/my-set.git".into()), ..signed_in.clone() };
        assert_eq!(shared.github_page().as_deref(), Some("https://github.com/fc-io/my-set"));
        let github = menu(&dump(&shared), "GitHub");
        assert_eq!(
            github,
            format!(
                "Sign Out (fclawbot)\n---\nOpen from GitHub…\nOpen on GitHub\nInvite People…\n---\nSync Now\n(Force Sync…)\nUpdate README\n{folder}"
            )
        );
        let conflicts = MenuState { conflicts: true, ..shared };
        assert!(
            menu(&dump(&conflicts), "GitHub")
                .ends_with(&format!("---\nSync Now\nForce Sync…\nUpdate README\nResolve Changes…\n{folder}"))
        );

        // A GitHub copy that doesn't sync yet: Turn On Syncing… instead of
        // Share on GitHub….
        let copy = MenuState { github_copy: true, ..signed_in.clone() };
        assert_eq!(
            menu(&dump(&copy), "GitHub"),
            format!("Sign Out (fclawbot)\n---\nOpen from GitHub…\nTurn On Syncing…\n{folder}")
        );

        // Shared with a remote not on GitHub: no page, no invitations.
        let elsewhere = MenuState { remote: Some("/tmp/remote.git".into()), ..signed_in };
        assert_eq!(
            menu(&dump(&elsewhere), "GitHub"),
            format!(
                "Sign Out (fclawbot)\n---\nOpen from GitHub…\n---\nSync Now\n(Force Sync…)\nUpdate README\n{folder}"
            )
        );
    }

    #[test]
    fn set_items_follow_the_set() {
        let none = MenuState { has_runs: false, ..creature_tab() };
        let print = menu(&dump(&none), "Print");
        assert!(print.contains("(Open Print Run or Boosters)\n---\nExport to Cockatrice\n"), "{print}");
        // Printing is File ▸ Print… (the Print page), with or without runs:
        // it prints every card too.
        assert!(!print.contains("Print…"), "{print}");
        assert!(menu(&dump(&none), "File").ends_with("Close All\n---\nPrint…\n"));

        let sample = MenuState { sample_copy: true, ..creature_tab() };
        assert!(menu(&dump(&sample), "File").contains("Open Sample Set\nReset Sample Set…\n"));

        let legacy = MenuState { scope: Scope { legacy_folders: true, ..creature_tab().scope }, ..creature_tab() };
        assert!(menu(&dump(&legacy), "Set").contains("\nRename Folders to card/ and card art/\n"));
    }

    #[test]
    fn the_palette_leaves_out_what_the_menus_hide_or_grey_out() {
        let applies = |state: &MenuState, name: &str| COMMANDS.iter().find(|c| c.name == name).unwrap().applies(state);
        let state = creature_tab();
        assert!(applies(&state, "GitHub: Sign In…"));
        assert!(!applies(&state, "GitHub: Sign Out"));
        assert!(!applies(&state, "View: Flip Card (front / back)"));
        assert!(applies(&state, "Card: Suggest Power/Toughness"));
        assert!(!applies(&state, "Card: Suggest Loyalty"));
        let other = MenuState { scope: Scope::default(), ..state };
        assert!(!applies(&other, "Card: Duplicate"));
        assert!(applies(&other, "File: Print…"));
    }

    #[test]
    fn every_menu_command_is_in_its_menu_once_in_order() {
        fn flat(entries: &[Entry]) -> Vec<&Entry> {
            entries
                .iter()
                .flat_map(|entry| match entry {
                    Entry::Submenu(_, items) => flat(items),
                    entry => vec![entry],
                })
                .collect()
        }
        // Between them, these show every item.
        let everything = MenuState {
            names_in_english: true,
            github_user: Some("fclawbot".into()),
            remote: Some("https://github.com/fc-io/my-set.git".into()),
            conflicts: true,
            github_copy: true,
            sample_copy: true,
            updates: true,
            scope: Scope { legacy_folders: true, ..creature_tab().scope },
            ..creature_tab()
        };
        // And Constructed's own commands, on a deck.
        let deck = Scope { deck: true, collection: true, ..Scope::default() };
        let constructed = MenuState { constructed: Some(false), scope: deck, ..MenuState::default() };
        let remote = Some("https://github.com/fc-io/nordic.git".into());
        let shared_collection = MenuState { remote, conflicts: true, ..constructed.clone() };
        // And Limited's, on a set.
        let set = Scope { limited_set: true, ..Scope::default() };
        let limited = MenuState { limited: Some(false), scope: set, ..MenuState::default() };
        let states = [creature_tab(), everything, constructed, shared_collection, limited];
        let trees: Vec<_> = states.iter().map(tree).collect();
        for command in COMMANDS {
            let Some(spot) = command.menu else { continue };
            let found: Vec<usize> = trees
                .iter()
                .map(|tree| {
                    tree.iter().find(|(menu, _)| *menu == spot.menu).map_or(0, |(_, entries)| {
                        flat(entries)
                            .into_iter()
                            .filter(|entry| matches!(entry, Entry::Command(c) if std::ptr::eq(*c, command)))
                            .count()
                    })
                })
                .collect();
            assert!(found.iter().all(|n| *n <= 1) && found.contains(&1), "{}: {found:?}", command.name);
        }
        for menu in crate::commands::MenuBar::ALL {
            let mut orders: Vec<u16> = COMMANDS
                .iter()
                .filter_map(|command| command.menu.filter(|spot| spot.menu == menu).map(|spot| spot.order))
                .collect();
            orders.sort();
            assert!(orders.windows(2).all(|pair| pair[0] < pair[1]), "{menu:?}: {orders:?}, orders must differ");
        }
        for tree in &trees {
            for (_, entries) in tree {
                assert!(!matches!(entries.first(), Some(Entry::Separator)));
                assert!(!entries.windows(2).any(|pair| matches!(pair, [Entry::Separator, Entry::Separator])));
            }
        }
    }
}
