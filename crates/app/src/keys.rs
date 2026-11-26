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

/// `spec` for macOS (`mac`) or Windows and Linux.
fn format(spec: &str, mac: bool) -> String {
    spec.split(' ').filter(|chord| !chord.is_empty()).map(|chord| chord_label(chord, mac)).collect::<Vec<_>>().join(" ")
}

fn chord_label(chord: &str, mac: bool) -> String {
    let mut modifiers = Modifiers::default();
    let mut rest = chord;
    loop {
        let Some((name, after)) = rest.split_once('-') else { break };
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
        ("tab", true) => "⇥",
        ("escape", true) => "⎋",
        ("escape", false) => "Esc",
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
}
