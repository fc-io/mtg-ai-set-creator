//! The app's keys, every window's (`docs/shortcuts.md`).

use gpui_kit::*;

use super::*;

/// The app's keys; see the README's "Shortcuts". `secondary` is ⌘ on
/// macOS and Ctrl on Windows and Linux (where `cmd` would be the Windows
/// key, whose shortcuts the system takes).
pub fn bind_keys(cx: &mut App) {
    bind_pane_keys(cx);
    drafts::bind_keys(cx);
    // The file tree, as Zed's project panel (⌃0 on macOS, below).
    tree_nav::bind_keys(cx);
    crate::deck_sections::bind_keys(cx);
    crate::deck_view::quick_add::bind_keys(cx);
    constructed::bind_constructed_keys(cx);
    crate::selectable::bind_keys(cx);
    crate::textarea_keys::bind_keys(cx);
    cx.bind_keys([KeyBinding::new("ctrl-space", gpui_kit::component::input::ShowCompletions, Some("TomlEditor"))]);
    // Ctrl shortcuts as Zed's on macOS; elsewhere Ctrl is `secondary`,
    // where ⌃R and ⌃0 would clash with Ctrl+R and Ctrl+0.
    if cfg!(target_os = "macos") {
        cx.bind_keys([KeyBinding::new("ctrl-r", SwitchSet, None), KeyBinding::new("ctrl-0", FocusProjectPanel, None)]);
    }
    cx.bind_keys([
        KeyBinding::new("secondary-b", ToggleLeftDock, None),
        KeyBinding::new("secondary-r", ToggleRightDock, None),
        KeyBinding::new("secondary-e", ToggleCardView, None),
        KeyBinding::new("secondary-shift-k", ToggleCardSidebar, None),
        KeyBinding::new("secondary-shift-f", FlipCard, None),
        // Flag the card for later review (flags.rs).
        KeyBinding::new("secondary-shift-l", FlagForReview, None),
        KeyBinding::new("alt-secondary-right", RotateClockwise, None),
        KeyBinding::new("alt-secondary-left", RotateCounterclockwise, None),
        KeyBinding::new("secondary-w", CloseActiveTab, Some("!DraftWindow")),
        KeyBinding::new("secondary-shift-]", ActivateNextTab, None),
        KeyBinding::new("secondary-shift-[", ActivatePreviousTab, None),
        KeyBinding::new("ctrl-tab", ActivateNextTab, None),
        KeyBinding::new("ctrl-shift-tab", ActivatePreviousTab, None),
        KeyBinding::new("secondary-o", OpenFolder, None),
        // The set switcher, as Zed's recent projects (and ⌃R on macOS, below).
        KeyBinding::new("alt-secondary-o", SwitchSet, None),
        KeyBinding::new("secondary-n", NewCard, None),
        KeyBinding::new("secondary-shift-n", NewSet, None),
        KeyBinding::new("secondary-shift-a", FocusAgent, None),
        KeyBinding::new("secondary-shift-e", ExportCockatrice, None),
        KeyBinding::new("alt-secondary-shift-p", Print, None),
        KeyBinding::new("secondary-shift-r", OpenPrintRun, None),
        KeyBinding::new("secondary-shift-o", OpenSetOverview, None),
        // Cards and Issues, beside set.toml in the tree (set_views.rs).
        KeyBinding::new("secondary-shift-c", OpenCards, None),
        KeyBinding::new("secondary-shift-i", OpenIssues, None),
        KeyBinding::new("alt-secondary-c", OpenCreatures, None),
        KeyBinding::new("alt-secondary-m", OpenManaCosts, None),
        KeyBinding::new("alt-secondary-n", OpenNews, None),
        // Set history, as Safari's History.
        KeyBinding::new("secondary-y", OpenHistory, None),
        KeyBinding::new("secondary-=", ZoomIn, None),
        KeyBinding::new("secondary-+", ZoomIn, None),
        KeyBinding::new("secondary--", ZoomOut, None),
        KeyBinding::new("secondary-0", ResetZoom, None),
        // The layout overlay (card_tab/overlay.rs): hidden, for tuning.
        // Never Option alone with a printable key: on macOS Option types
        // characters (Option+[ is å on Swedish layouts), which a global
        // binding would take from the text field.
        KeyBinding::new("alt-secondary-shift-l", ToggleLayoutOverlay, None),
        KeyBinding::new("alt-secondary-]", OverlayMoreOpaque, None),
        KeyBinding::new("alt-secondary-[", OverlayLessOpaque, None),
        KeyBinding::new("secondary-,", OpenSettings, None),
        KeyBinding::new("secondary-q", Quit, None),
        KeyBinding::new("secondary-m", MinimizeWindow, None),
        // The pickers: Zed's command palette, Go to File (finder.rs; ⌘T too).
        KeyBinding::new("secondary-shift-p", ToggleCommandPalette, None),
        KeyBinding::new("secondary-t", GoToFile, None),
        KeyBinding::new("secondary-p", GoToFile, None),
    ]);
}
