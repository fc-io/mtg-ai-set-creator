//! The page has every shortcut that works and none that doesn't.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::{App, KeyBindingContextPredicate, Keystroke, TestAppContext, VisualTestContext};

use super::page::ShortcutsPage;
use super::{Gesture, Group, Key, On, Part, Press, Row, SECTIONS, Section, Source, System, doc};
use crate::commands::{COMMANDS, Place};

fn rows() -> impl Iterator<Item = (&'static Section, &'static Group, &'static Row)> {
    let groups = SECTIONS.iter().flat_map(|section| section.groups.iter().map(move |group| (section, group)));
    groups.flat_map(|(section, group)| group.rows.iter().map(move |row| (section, group, row)))
}

fn keys() -> impl Iterator<Item = (&'static Row, &'static Key)> {
    rows().flat_map(|(_, _, row)| row.keys.iter().map(move |key| (row, key)))
}

fn context(text: &str) -> String {
    KeyBindingContextPredicate::parse(text).unwrap().to_string()
}

/// A binding: its keys, its action without the namespace, its context.
type Binding = (String, String, String);

fn strokes(spec: &str) -> String {
    let one = |keys: &str| {
        let keys = Keystroke::parse(keys).unwrap();
        crate::keys::keystroke(&keys.modifiers, &keys.key)
    };
    spec.split(' ').map(one).collect::<Vec<_>>().join(" ")
}

/// The keymap's bindings.
fn keymap(cx: &App) -> Vec<Binding> {
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    let binding = |binding: &gpui_kit::KeyBinding| {
        let keys = binding.keystrokes().iter().map(|keys| crate::keys::keystroke(keys.modifiers(), keys.key()));
        let context = binding.predicate().map(|on: Rc<KeyBindingContextPredicate>| on.to_string());
        let action = binding.action().name().rsplit("::").next().unwrap().to_owned();
        (keys.collect::<Vec<_>>().join(" "), action, context.unwrap_or_default())
    };
    keymap.bindings().map(binding).collect()
}

/// The table's keys that are the keymap's on this system.
fn listed() -> BTreeSet<Binding> {
    let bound = |(_, key): (&Row, &Key)| match (key.press, key.source) {
        (Press::Keys(spec), Source::Bound(action, on)) if key.works_on(System::HERE) => {
            Some((strokes(spec), action.to_owned(), on.map(context).unwrap_or_default()))
        }
        _ => None,
    };
    keys().filter_map(bound).collect()
}

/// Contexts of the component library's own parts, which move in a list, a
/// menu or a calendar as everywhere ("Menus, dialogs and dragging").
fn is_part(context: &str) -> bool {
    !context.is_empty() && context != "Input"
}

/// The component library's text field keys the page leaves out, and why.
const PLAIN: &[(&[&str], &str)] = &[
    (&["Backspace", "Delete", "Enter", "Escape"], "what the key itself says"),
    (&["MoveUp", "MoveDown", "MoveLeft", "MoveRight"], "the arrows"),
    (
        &[
            "SelectUp",
            "SelectDown",
            "SelectLeft",
            "SelectRight",
            "SelectToStart",
            "SelectToEnd",
            "SelectToStartOfLine",
            "SelectToEndOfLine",
            "SelectToPreviousWordStart",
            "SelectToNextWordEnd",
        ],
        "\"Select as the pointer or the keys above move\"",
    ),
    (&["ToggleCodeActions"], "the app's editors have no code actions"),
    (&["AddCursorAbove", "AddCursorBelow"], "listed with one of their keys"),
    (&["ToggleInspector"], "GPUI's own, in debug builds only"),
];

#[gpui_kit::test]
fn every_binding_is_on_the_page_and_every_key_on_it_is_bound(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        let library: BTreeSet<Binding> = keymap(cx).into_iter().collect();
        crate::workspace::bind_keys(cx);
        let all: BTreeSet<Binding> = keymap(cx).into_iter().collect();
        let listed = listed();
        let plain = |action: &str| PLAIN.iter().any(|(actions, _)| actions.contains(&action));
        let missing: Vec<_> = all
            .difference(&listed)
            .filter(|binding| !(library.contains(binding) && (is_part(&binding.2) || plain(&binding.1))))
            .collect();
        assert!(missing.is_empty(), "add these to shortcuts/table.rs: {missing:#?}");
        let gone: Vec<_> = listed.difference(&all).collect();
        assert!(gone.is_empty(), "no longer bound, take them out of shortcuts/table.rs: {gone:#?}");
    });
}

/// One place's keys do one thing: the app's bindings for the same keys in
/// the same context have the same action.
#[gpui_kit::test]
fn no_keys_are_bound_twice(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        let library = keymap(cx).len();
        crate::workspace::bind_keys(cx);
        let mut actions: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
        for (keys, action, context) in keymap(cx).into_iter().skip(library) {
            actions.entry((keys, context)).or_default().insert(action);
        }
        actions.retain(|_, actions| actions.len() > 1);
        assert!(actions.is_empty(), "{actions:#?}");
    });
}

/// A command is called what its menu, or the palette, calls it, and is in
/// the section of the windows that have it.
#[gpui_kit::test]
fn commands_have_their_menus_names_and_sections(cx: &mut TestAppContext) {
    cx.update(|_| {
        let mut wrong = Vec::new();
        for (section, _, row) in rows() {
            let Some(name) = row.keys.iter().find_map(|key| match key.source {
                Source::Bound(action, None) => Some(action),
                Source::Bound(action, Some("Constructed" | "DraftWindow")) => Some(action),
                _ => None,
            }) else {
                continue;
            };
            let named = |command: &&crate::commands::Command| (command.action)().name().ends_with(&format!("::{name}"));
            let commands: Vec<_> = COMMANDS.iter().filter(named).collect();
            let Some(command) = commands.first() else { continue };
            // Labels that change with the window: the name after the colon.
            let label = command.menu.and_then(|spot| spot.label).filter(|label| !label.contains('{'));
            let label = label.unwrap_or_else(|| command.name.split_once(": ").unwrap().1);
            let label = label.trim_end_matches('…').split(" (").next().unwrap();
            if row.what != label {
                wrong.push(format!("{name}: {:?}, in its menu {label:?}", row.what));
            }
            // Play Mode's other pages have full screen too, with the same key.
            let place = match commands.len() {
                1 => command.place,
                _ => Place::Both,
            };
            let right = match place {
                Place::Both => section.part == Part::Common,
                Place::Set => section.part == Part::SetCreation || name == "OpenDrafts",
                Place::Constructed => section.part == Part::Constructed || name == "ToggleDraftFullscreen",
                Place::Limited => section.part == Part::Limited,
            };
            if !right {
                wrong.push(format!("{name} is in {}, its command is for {place:?}", section.title));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    });
}

// Keys and the mouse handled in code

/// What the source handles that isn't a shortcut of its own, and why.
const NOT_SHORTCUTS: &[(&str, &[&str], &str)] = &[
    ("agent/panel/text.rs", &["middle"], "a middle click on a link opens it, as a click does"),
    ("constructed_view/overview/select.rs", &["alt", "control"], "keys with these are not its own"),
    ("draft_view/pages.rs", &["alt", "control", "platform"], "keys with these are not its own"),
    ("game_view/deleting.rs", &["double"], "a double-click on Delete deletes once"),
    ("game_view/input.rs", &["tab"], "TurnTable's, in the keymap"),
    ("game_view/input.rs", &["="], "+ without Shift on the keyboards that have it there"),
    ("game_view/input.rs", &["−"], "the minus sign some keyboards type"),
];

const NAMED_KEYS: [&str; 16] = [
    "escape",
    "enter",
    "space",
    "tab",
    "delete",
    "backspace",
    "up",
    "down",
    "left",
    "right",
    "home",
    "end",
    "pageup",
    "pagedown",
    "insert",
    "f2",
];

fn is_key(text: &str) -> bool {
    let mut chars = text.chars();
    let one = matches!((chars.next(), chars.next()), (Some(c), None) if !c.is_whitespace() && c != '/');
    one || NAMED_KEYS.contains(&text)
}

/// The keys `code` compares a keystroke's key with, and the mouse gestures
/// and held keys it asks about.
fn handled(code: &str) -> BTreeSet<String> {
    let code: String = code
        .split("#[cfg(test)]\nmod tests {")
        .next()
        .unwrap()
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .map(|line| format!("{line}\n"))
        .collect();
    let mut found = BTreeSet::new();
    for (token, uses) in [
        ("shift", &[".shift"][..]),
        ("alt", &[".alt"]),
        ("control", &[".control"]),
        ("platform", &[".platform"]),
        ("secondary", &[".secondary()"]),
        ("double", &["click_count()"]),
        ("middle", &["MouseButton::Middle"]),
        ("pinch", &["on_pinch("]),
    ] {
        // `modifiers.shift`, `held.shift`, `m.shift`; not `event.shift`.
        let on = ["modifiers", "modifiers()", "held", "m"];
        let mut lines = code.lines();
        if lines.any(|line| {
            uses.iter().any(|word| match word.starts_with('.') {
                true => line.match_indices(word).any(|(at, _)| {
                    let ends = |on: &&str| {
                        line[..at].strip_suffix(*on).is_some_and(|b| !b.ends_with(|c: char| c.is_alphanumeric()))
                    };
                    let whole = !line[at + word.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_');
                    whole && on.iter().any(ends)
                }),
                false => line.contains(word),
            })
        }) {
            found.insert(token.to_string());
        }
    }
    // A wheel is a shortcut with a key held: the held key is found above.
    if !code.contains("eystroke") && !code.contains("key: &str, cx") {
        return found;
    }
    for line in code.lines() {
        let compared = |before: &str, after: &str| {
            let after = after.trim_start();
            let before = before.trim_end();
            before.ends_with("key ==")
                || before.ends_with("key !=")
                || line.contains("matches!(")
                || ((line.contains("=>") || line.trim_end().ends_with('|') || line.trim_start().starts_with('|'))
                    && (after.starts_with("=>")
                        || after.starts_with('|')
                        || after.starts_with("if ")
                        || (before.ends_with('(') && after.starts_with(','))))
        };
        let parts: Vec<&str> = line.split('"').collect();
        for ix in (1..parts.len()).step_by(2) {
            if is_key(parts[ix]) && compared(parts[ix - 1], parts.get(ix + 1).unwrap_or(&"")) {
                found.insert(parts[ix].to_string());
            }
        }
    }
    found
}

/// What the tests look for in the source for `key`.
fn asks(key: &Key) -> Vec<String> {
    let held = |held: &str| match (held, key.on) {
        ("", _) => None,
        ("ctrl", _) => Some("control".to_string()),
        (held, _) => Some(held.to_string()),
    };
    match key.press {
        Press::Keys("") | Press::Text(_) => Vec::new(),
        Press::Keys(spec) => {
            // The key may be "-" or "+".
            let at = spec[..spec.len() - 1].rfind('-').map_or(0, |at| at + 1);
            let holds = spec[..at].split('-').filter_map(held);
            holds.chain([spec[at..].to_string()]).collect()
        }
        Press::Mouse(with, gesture) => {
            let does = match gesture {
                Gesture::DoubleClick => Some("double"),
                Gesture::MiddleClick | Gesture::MiddleDrag => Some("middle"),
                Gesture::Pinch => Some("pinch"),
                _ => None,
            };
            held(with).into_iter().chain(does.map(str::to_string)).collect()
        }
    }
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.contains("test") {
            continue;
        }
        if path.is_dir() {
            sources(&path, out);
        } else if name.ends_with(".rs") && !["screenshot.rs", "script.rs"].contains(&&*name) {
            out.push(path);
        }
    }
}

#[test]
fn every_key_and_gesture_the_code_handles_is_on_the_page() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    let mut in_code: BTreeSet<(String, String)> = BTreeSet::new();
    for path in files {
        let name = path.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
        // The names of keys, and this page's own list of them.
        if name == "keys.rs" || name == "shortcuts/table.rs" {
            continue;
        }
        let code = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        in_code.extend(handled(&code).into_iter().map(|token| (name.clone(), token)));
    }
    let mut on_page: BTreeSet<(String, String)> = BTreeSet::new();
    let mut gone = Vec::new();
    for (row, key) in keys() {
        let Source::Handled(files) = key.source else { continue };
        let asks = asks(key);
        // A key handled in several files is in at least one of them.
        for ask in &asks {
            let mut there: Vec<_> = files.iter().map(|file| (file.to_string(), ask.clone())).collect();
            // `secondary` may be asked as `platform || control`.
            if ask == "secondary" {
                for held in ["control", "platform"] {
                    there.extend(files.iter().map(|file| (file.to_string(), held.to_string())));
                }
            }
            if !there.iter().any(|at| in_code.contains(at)) {
                gone.push(format!("{:?}: {ask} in {files:?}", row.what));
            }
            on_page.extend(there);
        }
    }
    assert!(gone.is_empty(), "no longer handled, take them out of shortcuts/table.rs: {gone:#?}");
    let excused = |(file, token): &&(String, String)| {
        NOT_SHORTCUTS.iter().any(|(of, tokens, _)| of == file && tokens.contains(&token.as_str()))
    };
    let missing: Vec<_> = in_code.difference(&on_page).filter(|at| !excused(at)).collect();
    assert!(missing.is_empty(), "add these to shortcuts/table.rs (or NOT_SHORTCUTS, with why): {missing:#?}");
    for (file, tokens, why) in NOT_SHORTCUTS {
        for token in *tokens {
            assert!(in_code.contains(&(file.to_string(), token.to_string())), "{file} has no {token} left: {why}");
        }
    }
}

/// The scan above sees a new handler, however it is written.
#[test]
fn the_scan_finds_keys_and_held_keys() {
    let code = r#"
        fn on_key(&mut self, event: &KeyDownEvent) {
            match event.keystroke.key.as_str() {
                "q" | "pageup" => {}
                "enter" if event.keystroke.modifiers.shift => {}
                _ if event.keystroke.key == "f2" => {}
                ("tab", _) => {}
            }
            // "z" => a comment
            let label = keys::label("escape");
            if held.secondary() || e.click_count() == 2 {}
        }
"#;
    let found = handled(code);
    assert_eq!(
        found.iter().map(String::as_str).collect::<Vec<_>>(),
        ["double", "enter", "f2", "pageup", "q", "secondary", "shift", "tab"]
    );
}

// The page and the doc

#[test]
fn five_sections_in_order_each_row_said_once() {
    let titles: Vec<_> = SECTIONS.iter().map(|section| section.title).collect();
    assert_eq!(titles, ["Common", "Set Creation", "Constructed", "Limited", "Gameplay"]);
    let parts = [Part::Common, Part::SetCreation, Part::Constructed, Part::Limited, Part::Gameplay];
    assert_eq!(SECTIONS.iter().map(|section| section.part).collect::<Vec<_>>(), parts);
    let mut seen = BTreeSet::new();
    for (section, group, row) in rows() {
        assert!(!row.keys.is_empty(), "{}", row.what);
        assert!(seen.insert((section.title, group.title, row.what)), "{} twice in {}", row.what, group.title);
        assert!(!row.what.ends_with(['.', '…']) && !row.note.ends_with('.'), "{}: {}", row.what, row.note);
    }
}

#[test]
fn keys_read_as_each_system_writes_them() {
    let key = |press| Key { press, source: Source::Elsewhere, on: On::Every };
    let both = |press| (key(press).label(true), key(press).label(false));
    // As keys.rs writes them, whose tests have the symbols.
    let command = |spec| crate::keys::format(spec, true);
    let is = |mac: &str, other: &str| (mac.to_string(), other.to_string());
    assert_eq!(
        both(Press::Keys("secondary-k secondary-left")),
        is(&command("secondary-k secondary-left"), "Ctrl+K Ctrl+Left")
    );
    assert_eq!(both(Press::Mouse("secondary", Gesture::Click)), is(&(command("secondary") + "-click"), "Ctrl+click"));
    assert_eq!(both(Press::Mouse("space", Gesture::Drag)), is("Space-drag", "Space+drag"));
    assert_eq!(both(Press::Mouse("", Gesture::DoubleClick)), is("Double-click", "Double-click"));
}

/// The component library's keys for another cursor differ on each system;
/// Ctrl+Alt with an arrow is often the desktop's on Linux.
#[test]
fn each_system_has_its_own_keys_for_another_cursor() {
    let row = rows().find(|(_, _, row)| row.what == "Add a cursor above").unwrap().2;
    assert_eq!(row.labels(System::Mac), [crate::keys::format("cmd-alt-up", true)]);
    assert_eq!(row.labels(System::Windows), [crate::keys::format("ctrl-alt-up", false)]);
    assert_eq!(row.labels(System::Linux), [crate::keys::format("shift-alt-up", false)]);
}

/// `docs/shortcuts.md` has the same tables; `UPDATE_SHORTCUTS=1` writes them.
#[test]
fn the_doc_has_the_pages_content() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/shortcuts.md");
    let file = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    let updated = doc::updated(&file).expect("docs/shortcuts.md has lost its marks");
    if std::env::var_os("UPDATE_SHORTCUTS").is_some() {
        std::fs::write(&path, updated).unwrap();
        return;
    }
    assert!(file == updated, "run UPDATE_SHORTCUTS=1 cargo test -p app shortcuts");
}

fn page(part: Part, cx: &mut TestAppContext) -> (gpui_kit::Entity<ShortcutsPage>, VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::workspace::bind_keys(cx);
        super::open(part, cx);
    });
    cx.run_until_parked();
    let (window, page) = cx.update(|cx| ShortcutsPage::shown(cx)).unwrap();
    (page, VisualTestContext::from_window(window, cx))
}

fn top(cx: &mut VisualTestContext, section: &'static str) -> f32 {
    f32::from(cx.debug_bounds(section).expect(section).top())
}

#[gpui_kit::test]
fn the_page_opens_at_its_section_and_a_click_goes_to_another(cx: &mut TestAppContext) {
    let (page, mut window) = page(Part::Constructed, cx);
    let cx = &mut window;
    assert_eq!(cx.window_title().as_deref(), Some("Keyboard Shortcuts"));
    // The top of the list: under the search box, not behind it.
    let start = top(cx, "shortcuts-section-Constructed");
    assert!((30. ..120.).contains(&start), "{start}");
    for (link, section, part) in [
        ("shortcuts-Gameplay", "shortcuts-section-Gameplay", Part::Gameplay),
        ("shortcuts-Common", "shortcuts-section-Common", Part::Common),
        ("shortcuts-Set Creation", "shortcuts-section-Set Creation", Part::SetCreation),
        ("shortcuts-Limited", "shortcuts-section-Limited", Part::Limited),
    ] {
        let at = cx.debug_bounds(link).unwrap().center();
        cx.simulate_click(at, Default::default());
        cx.run_until_parked();
        assert!((top(cx, section) - start).abs() < 2., "{section} at {}, not {start}", top(cx, section));
        assert_eq!(page.read_with(cx, |page, _| page.at()), part);
    }
}

#[gpui_kit::test]
fn the_search_finds_by_name_and_by_keys_and_esc_clears_then_closes(cx: &mut TestAppContext) {
    let (page, mut window) = page(Part::Limited, cx);
    let cx = &mut window;
    let all = page.read_with(cx, |page, cx| page.rows(cx).len());
    cx.simulate_input("mulligan");
    cx.run_until_parked();
    assert_eq!(page.read_with(cx, |page, cx| page.rows(cx)), [(Part::Gameplay, "Mulligan")]);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(page.read_with(cx, |page, cx| page.rows(cx).len()), all);
    cx.simulate_input("ctrl+shift+p");
    cx.run_until_parked();
    let found = page.read_with(cx, |page, cx| page.rows(cx));
    assert!(found.contains(&(Part::Common, "Command Palette")), "{found:?}");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(cx.cx.windows().len(), 0, "closed");
}

#[gpui_kit::test]
fn opening_it_again_keeps_one_window_and_goes_to_the_section(cx: &mut TestAppContext) {
    let (page, mut window) = page(Part::Common, cx);
    window.simulate_input("mulligan");
    window.run_until_parked();
    cx.update(|cx| super::open(Part::Limited, cx));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    assert_eq!(page.read_with(cx, |page, _| page.at()), Part::Limited);
    let start = top(&mut window, "shortcuts-section-Limited");
    assert!((30. ..120.).contains(&start), "{start}");
    window.simulate_keystrokes("secondary-w");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
}
