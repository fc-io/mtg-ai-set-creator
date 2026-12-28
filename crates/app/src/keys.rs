//! Shortcuts as the UI shows them, for the platform the app runs on:
//! "⌘⇧F" on macOS, "Ctrl+Shift+F" on Windows and Linux. Every shortcut
//! in UI text goes through here, written as the keymap writes it
//! (`secondary-shift-f`; `workspace::bind_keys`), so the text matches
//! the keys that work: `secondary` is ⌘ on macOS and Ctrl elsewhere.

use gpui_kit::Modifiers;

/// `spec`, as the keymap writes it ("secondary-shift-f", chords split by
/// spaces), for this platform.
pub fn label(spec: &str) -> String {
    format(spec, cfg!(target_os = "macos"))
}

/// A keymap binding's keystroke for this platform.
pub fn keystroke(modifiers: &Modifiers, key: &str) -> String {
    parts(modifiers, key, cfg!(target_os = "macos"))
}

/// A keymap binding's keystroke as Windows and Linux show it, wherever the
/// app runs: the in-window menu bar's ([`crate::menu_bar`]), which macOS
/// draws only in tests. There `secondary` is bound to ⌘, which reads as
/// the Ctrl it is bound to elsewhere.
pub fn keystroke_off_mac(modifiers: &Modifiers, key: &str) -> String {
    let mut modifiers = *modifiers;
    if cfg!(target_os = "macos") && modifiers.platform {
        modifiers.platform = false;
        modifiers.control = true;
    }
    parts(&modifiers, key, false)
}

/// The first binding of `action` in the keymap, each keystroke written
/// by `keystroke` ([`keystroke`] or [`keystroke_off_mac`]); "" when
/// nothing is bound to it.
pub fn first_binding(
    action: &dyn gpui_kit::Action,
    cx: &gpui_kit::App,
    keystroke: fn(&Modifiers, &str) -> String,
) -> String {
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    keymap
        .bindings_for_action(action)
        .next()
        .map(|binding| {
            let keys = binding.keystrokes().iter().map(|keys| keystroke(keys.modifiers(), keys.key()));
            keys.collect::<Vec<_>>().join(" ")
        })
        .unwrap_or_default()
}

/// `spec` for macOS (`mac`) or Windows and Linux.
pub(crate) fn format(spec: &str, mac: bool) -> String {
    spec.split(' ').filter(|chord| !chord.is_empty()).map(|chord| chord_label(chord, mac)).collect::<Vec<_>>().join(" ")
}

fn chord_label(chord: &str, mac: bool) -> String {
    let mut modifiers = Modifiers::default();
    let mut rest = chord;
    while let Some((name, after)) = rest.split_once('-') {
        // The key itself may be "-" ("secondary--").
        if after.is_empty() {
            break;
        }
        match name {
            "ctrl" => modifiers.control = true,
            "alt" => modifiers.alt = true,
            "shift" => modifiers.shift = true,
            "cmd" => modifiers.platform = true,
            "fn" => modifiers.function = true,
            "secondary" if mac => modifiers.platform = true,
            "secondary" => modifiers.control = true,
            _ => break,
        }
        rest = after;
    }
    parts(&modifiers, rest, mac)
}

fn parts(modifiers: &Modifiers, key: &str, mac: bool) -> String {
    let key = key_name(key, mac);
    if mac {
        // gpui's order, as the macOS menus and the palette had it.
        let mut out = String::new();
        for (on, symbol) in [
            (modifiers.function, "fn "),
            (modifiers.control, "⌃"),
            (modifiers.alt, "⌥"),
            (modifiers.platform, "⌘"),
            (modifiers.shift, "⇧"),
        ] {
            if on {
                out.push_str(symbol);
            }
        }
        return out + &key;
    }
    let mut out: Vec<&str> = Vec::new();
    for (on, name) in [
        (modifiers.function, "Fn"),
        (modifiers.control, "Ctrl"),
        (modifiers.platform, if cfg!(target_os = "windows") { "Win" } else { "Super" }),
        (modifiers.alt, "Alt"),
        (modifiers.shift, "Shift"),
    ] {
        if on {
            out.push(name);
        }
    }
    out.push(&key);
    out.join("+")
}

fn key_name(key: &str, mac: bool) -> String {
    let named = match (key, mac) {
        ("secondary", true) | ("cmd", true) => "⌘",
        ("secondary", false) | ("ctrl", false) => "Ctrl",
        ("shift", true) => "⇧",
        ("shift", false) => "Shift",
        ("alt", true) => "⌥",
        ("alt", false) => "Alt",
        ("ctrl", true) => "⌃",
        ("enter", true) => "↵",
        ("backspace", true) => "⌫",
        // Words: few know ⎋ and ⇥.
        ("escape", _) => "Esc",
        ("pageup", _) => "Page Up",
        ("pagedown", _) => "Page Down",
        ("up", true) => "↑",
        ("down", true) => "↓",
        ("left", true) => "←",
        ("right", true) => "→",
        ("-", true) => "−",
        _ => {
            let mut chars = key.chars();
            return match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            };
        }
    };
    named.to_string()
}

#[cfg(test)]
mod tests {
    use super::format;

    #[test]
    fn macos_uses_symbols() {
        assert_eq!(format("secondary-shift-f", true), "⌘⇧F");
        assert_eq!(format("alt-secondary-right", true), "⌥⌘→");
        assert_eq!(format("alt-secondary-shift-l", true), "⌥⌘⇧L");
        assert_eq!(format("ctrl-r", true), "⌃R");
        assert_eq!(format("secondary--", true), "⌘−");
        assert_eq!(format("secondary-+", true), "⌘+");
        assert_eq!(format("secondary-,", true), "⌘,");
        assert_eq!(format("secondary-enter", true), "⌘↵");
        assert_eq!(format("alt-[ alt-]", true), "⌥[ ⌥]");
        assert_eq!(format("shift", true), "⇧");
        assert_eq!(format("shift-escape", true), "⇧Esc");
        assert_eq!(format("pagedown", true), "Page Down");
        assert_eq!(format("ctrl-tab", true), "⌃Tab");
    }

    #[test]
    fn windows_and_linux_spell_them_out() {
        assert_eq!(format("secondary-shift-f", false), "Ctrl+Shift+F");
        assert_eq!(format("alt-secondary-right", false), "Ctrl+Alt+Right");
        assert_eq!(format("alt-secondary-shift-l", false), "Ctrl+Alt+Shift+L");
        assert_eq!(format("secondary--", false), "Ctrl+-");
        assert_eq!(format("secondary-+", false), "Ctrl++");
        assert_eq!(format("secondary-0", false), "Ctrl+0");
        assert_eq!(format("secondary-enter", false), "Ctrl+Enter");
        assert_eq!(format("shift-enter", false), "Shift+Enter");
        assert_eq!(format("escape", false), "Esc");
        assert_eq!(format("alt-[ alt-]", false), "Alt+[ Alt+]");
        assert_eq!(format("shift", false), "Shift");
    }

    /// Reopen Closed Tab is Zed's: ⌘⇧T on macOS, Ctrl+Shift+T on
    /// Windows and Linux, and nothing else has those keys.
    #[gpui_kit::test]
    fn reopen_closed_tab_is_bound_on_every_platform(cx: &mut gpui_kit::TestAppContext) {
        use crate::workspace::ReopenClosedTab;
        assert_eq!(format("secondary-shift-t", true), "⌘⇧T");
        assert_eq!(format("secondary-shift-t", false), "Ctrl+Shift+T");
        cx.update(|cx| {
            crate::workspace::bind_keys(cx);
            assert_eq!(crate::commands::keys_for(&ReopenClosedTab, cx), super::label("secondary-shift-t"));
            assert_eq!(crate::menu_bar::shortcut(&ReopenClosedTab, cx), "Ctrl+Shift+T");
            let keymap = cx.key_bindings();
            let keymap = keymap.borrow();
            let on_keys: Vec<&str> = keymap
                .bindings()
                .filter(|binding| {
                    let [keys] = binding.keystrokes() else { return false };
                    let m = keys.modifiers();
                    keys.key() == "t" && m.shift && m.secondary() && !m.alt
                })
                .map(|binding| binding.action().name())
                .collect();
            assert_eq!(on_keys, ["workspace::ReopenClosedTab"]);
        });
    }

    /// UI text spells shortcuts through `label`, so Windows and Linux
    /// never show macOS's symbols: only this file and comments may.
    #[test]
    fn no_hard_coded_macos_keys_in_ui_text() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        let mut dirs = vec![src];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                if path.extension().is_none_or(|ext| ext != "rs") || path.ends_with("keys.rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                for (ix, line) in text.lines().enumerate() {
                    let code = line.trim_start();
                    if code.starts_with("//") {
                        continue;
                    }
                    let code = code.split(" // ").next().unwrap_or(code);
                    if code.contains(['⌘', '⌥', '⌃', '⇧']) {
                        found.push(format!("{}:{}: {}", path.display(), ix + 1, line.trim()));
                    }
                }
            }
        }
        assert!(found.is_empty(), "write these with keys::label:\n{}", found.join("\n"));
    }
}
