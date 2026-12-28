//! Help ▸ Keyboard Shortcuts: every shortcut of the app in one table
//! ([`table::SECTIONS`]), in five sections. The window ([`page`]) shows it
//! with this system's keys, and `docs/shortcuts.md` is written from it
//! ([`doc`]).
//!
//! A new shortcut is one line in the table. The tests fail without it: they
//! hold the table against the keymap (`workspace::bind_keys`), both ways,
//! and against the keys and the mouse with a key that the code handles by
//! itself, found by reading the source (`tests.rs`).

#[cfg(test)]
mod doc;
mod page;
mod table;
#[cfg(test)]
mod tests;

pub use page::open;
#[cfg(test)]
pub use page::shown_at;
#[cfg(feature = "screenshot")]
pub use page::window;
pub use table::SECTIONS;

use crate::keys;

/// The sections, in the page's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Common,
    SetCreation,
    Constructed,
    Limited,
    Gameplay,
}

pub struct Section {
    pub part: Part,
    pub title: &'static str,
    pub groups: &'static [Group],
}

pub struct Group {
    pub title: &'static str,
    /// Where its keys work, when the title doesn't say.
    pub note: &'static str,
    pub rows: &'static [Row],
}

pub struct Row {
    /// Any of them does it.
    pub keys: &'static [Key],
    /// A command's name as its menu has it, without the "…".
    pub what: &'static str,
    pub note: &'static str,
}

/// The systems a key works on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    Every,
    Mac,
    /// Windows and Linux.
    Others,
    Windows,
    Linux,
}

/// The system the keys are shown for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Mac,
    Windows,
    Linux,
}

impl System {
    /// The one the app runs on.
    pub const HERE: System = if cfg!(target_os = "macos") {
        System::Mac
    } else if cfg!(target_os = "windows") {
        System::Windows
    } else {
        System::Linux
    };

    fn is_mac(self) -> bool {
        self == System::Mac
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Click,
    DoubleClick,
    MiddleClick,
    Drag,
    MiddleDrag,
    Drop,
    Scroll,
    Pinch,
}

impl Gesture {
    fn name(self) -> &'static str {
        match self {
            Gesture::Click => "click",
            Gesture::DoubleClick => "double-click",
            Gesture::MiddleClick => "middle-click",
            Gesture::Drag => "drag",
            Gesture::MiddleDrag => "middle-button drag",
            Gesture::Drop => "drop",
            Gesture::Scroll => "scroll",
            Gesture::Pinch => "pinch",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Press {
    /// As the keymap writes them ("secondary-k e").
    Keys(&'static str),
    /// The mouse, with a key held ("" for none).
    Mouse(&'static str, Gesture),
    /// Anything else, as it is shown.
    Text(&'static str),
}

/// What makes a key work: the tests look for it there.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug)]
pub enum Source {
    /// The keymap: the action's name without its namespace, and the context.
    Bound(&'static str, Option<&'static str>),
    /// Handlers of their own, in these files (under `src/`).
    Handled(&'static [&'static str]),
    /// The component library's or the system's, which the tests can't see.
    Elsewhere,
}

#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub press: Press,
    pub source: Source,
    pub on: On,
}

impl Key {
    pub fn works_on(&self, system: System) -> bool {
        match self.on {
            On::Every => true,
            On::Mac => system.is_mac(),
            On::Others => !system.is_mac(),
            On::Windows => system == System::Windows,
            On::Linux => system == System::Linux,
        }
    }

    /// As the system writes it: "⌘⇧F" and "⇧-click" on macOS, "Ctrl+Shift+F"
    /// and "Shift+click" on Windows and Linux.
    pub fn label(&self, mac: bool) -> String {
        match self.press {
            Press::Keys(spec) => keys::format(spec, mac),
            Press::Text(text) => text.to_string(),
            Press::Mouse("", gesture) => {
                let name = gesture.name();
                name[..1].to_uppercase() + &name[1..]
            }
            Press::Mouse(held, gesture) => {
                let join = if mac { "-" } else { "+" };
                format!("{}{join}{}", keys::format(held, mac), gesture.name())
            }
        }
    }
}

impl Row {
    pub fn labels(&self, system: System) -> Vec<String> {
        self.keys.iter().filter(|key| key.works_on(system)).map(|key| key.label(system.is_mac())).collect()
    }

    /// Whether every word of `query` (lower case) is in the row, its keys
    /// (either system's way) or its headings.
    pub fn matches(&self, query: &str, section: &Section, group: &Group, system: System) -> bool {
        let mut text = [self.what, self.note, section.title, group.title].join(" ");
        for key in self.keys.iter().filter(|key| key.works_on(system)) {
            text = text + " " + &key.label(true) + " " + &key.label(false);
        }
        let text = text.to_lowercase();
        query.split_whitespace().all(|word| text.contains(word))
    }
}
