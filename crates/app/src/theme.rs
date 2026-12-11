//! Zed's default dark theme, One Dark, with Zed's UI font (IBM Plex Sans)
//! and buffer font (Lilex), after native-forska.ai's `ui::theme`.
//!
//! The shell reads [`colors`]. gpui-component (the code editor, inputs,
//! buttons) reads its own global theme, which [`init`] points at the same
//! palette.

use std::{borrow::Cow, rc::Rc};

use gpui_kit::component::theme::{Theme, ThemeConfig, ThemeMode};
use gpui_kit::*;

/// Zed's UI font size; spacing in rems scales with it.
pub const UI_FONT_SIZE: Pixels = px(16.);
/// Zed's `text_ui`, 14px.
pub const TEXT_UI_SIZE: Rems = rems(0.875);
/// Zed's `text_ui_sm`, 12px.
pub const TEXT_UI_SM_SIZE: Rems = rems(0.75);
pub const UI_FONT_FAMILY: &str = "IBM Plex Sans";
pub const BUFFER_FONT_FAMILY: &str = "Lilex";
/// 14 pt at 100%; in rems, so it follows the zoom (`crate::zoom`).
pub const BUFFER_FONT_SIZE: Rems = rems(0.875);
pub const BUFFER_LINE_HEIGHT: f32 = 1.618;

/// The One Dark colours the shell uses, named after Zed's theme keys.
#[derive(Clone, Copy, Debug)]
pub struct ThemeColors {
    pub background: Hsla,
    pub border: Hsla,
    pub border_variant: Hsla,
    pub border_focused: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    pub text_placeholder: Hsla,
    /// Zed's accent text: the filter's matches in the file tree.
    pub text_accent: Hsla,
    pub icon_muted: Hsla,
    pub ghost_element_hover: Hsla,
    pub ghost_element_active: Hsla,
    pub ghost_element_selected: Hsla,
    pub tab_bar_background: Hsla,
    pub tab_inactive_background: Hsla,
    pub tab_active_background: Hsla,
    pub panel_background: Hsla,
    pub editor_background: Hsla,
    pub title_bar_background: Hsla,
    pub status_bar_background: Hsla,
    pub element_background: Hsla,
    pub error: Hsla,
}

impl ThemeColors {
    pub fn one_dark() -> Self {
        Self {
            background: rgba(0x3b414dff).into(),
            border: rgba(0x464b57ff).into(),
            border_variant: rgba(0x363c46ff).into(),
            border_focused: rgba(0x47679eff).into(),
            text: rgba(0xdce0e5ff).into(),
            text_muted: rgba(0xa9afbcff).into(),
            text_placeholder: rgba(0x878a98ff).into(),
            text_accent: rgba(0x74ade8ff).into(),
            icon_muted: rgba(0xa9afbcff).into(),
            ghost_element_hover: rgba(0x363c46ff).into(),
            ghost_element_active: rgba(0x454a56ff).into(),
            ghost_element_selected: rgba(0x454a56ff).into(),
            tab_bar_background: rgba(0x2f343eff).into(),
            tab_inactive_background: rgba(0x2f343eff).into(),
            tab_active_background: rgba(0x282c33ff).into(),
            panel_background: rgba(0x2f343eff).into(),
            editor_background: rgba(0x282c33ff).into(),
            title_bar_background: rgba(0x3b414dff).into(),
            status_bar_background: rgba(0x3b414dff).into(),
            element_background: rgba(0x2e343eff).into(),
            error: rgba(0xd07277ff).into(),
        }
    }
}

impl Global for ThemeColors {}

pub fn colors(cx: &App) -> ThemeColors {
    *cx.global::<ThemeColors>()
}

/// gpui-component's theme, mapped onto One Dark so its menus match the shell.
const COMPONENT_THEME: &str = r##"{
  "name": "One Dark",
  "mode": "dark",
  "font.size": 16,
  "font.family": "IBM Plex Sans",
  "radius": 4,
  "radius.lg": 6,
  "shadow": true,
  "colors": {
    "background": "#282c33",
    "foreground": "#dce0e5",
    "border": "#464b57",
    "accent.background": "#363c46",
    "accent.foreground": "#dce0e5",
    "muted.background": "#2e343e",
    "muted.foreground": "#a9afbc",
    "popover.background": "#2f343e",
    "popover.foreground": "#dce0e5",
    "primary.background": "#74ade8",
    "primary.foreground": "#282c33",
    "primary.hover.background": "#85b8eb",
    "primary.active.background": "#5f9fe4",
    "secondary.background": "#2e343e",
    "secondary.foreground": "#dce0e5",
    "secondary.hover.background": "#363c46",
    "secondary.active.background": "#454a56",
    "button.background": "#2e343e",
    "button.foreground": "#dce0e5",
    "button.hover.background": "#363c46",
    "button.active.background": "#454a56",
    "input.border": "#464b57",
    "ring": "#47679e",
    "selection.background": "#74ade83d",
    "list.background": "#2f343e",
    "list.hover.background": "#363c46",
    "list.active.background": "#454a56",
    "list.active.border": "#47679e",
    "scrollbar.background": "#00000000",
    "scrollbar.thumb.background": "#c8ccd44c",
    "scrollbar.thumb.hover.background": "#c8ccd466",
    "drop_target.background": "#83899480",
    "drag.border": "#edeef0",
    "tab_bar.background": "#2f343e",
    "tab.background": "#2f343e",
    "tab.active.background": "#282c33",
    "tab.foreground": "#a9afbc",
    "tab.active.foreground": "#dce0e5",
    "title_bar.background": "#3b414d",
    "title_bar.border": "#464b57",
    "sidebar.background": "#2f343e",
    "sidebar.border": "#464b57",
    "sidebar.foreground": "#dce0e5",
    "window.border": "#464b57",
    "overlay": "#00000040"
  },
  "highlight": {
    "editor.foreground": "#acb2be",
    "editor.background": "#282c33",
    "editor.gutter.background": "#282c33",
    "editor.active_line.background": "#2f343ebf",
    "editor.line_number": "#4e5a5f",
    "editor.active_line_number": "#d0d4da",
    "editor.invisible": "#4e5a5f",
    "syntax": {
      "attribute": { "color": "#74ade8" },
      "boolean": { "color": "#bf956a" },
      "comment": { "color": "#5d636f" },
      "comment.doc": { "color": "#878e98" },
      "constant": { "color": "#dfc184" },
      "constructor": { "color": "#73ade9" },
      "embedded": { "color": "#dce0e5" },
      "emphasis": { "color": "#74ade8" },
      "emphasis.strong": { "color": "#bf956a", "font_weight": 700 },
      "enum": { "color": "#6eb4bf" },
      "function": { "color": "#73ade9" },
      "hint": { "color": "#788ca6" },
      "keyword": { "color": "#b477cf" },
      "label": { "color": "#74ade8" },
      "link_text": { "color": "#73ade9", "font_style": "italic" },
      "link_uri": { "color": "#6eb4bf" },
      "number": { "color": "#bf956a" },
      "operator": { "color": "#6eb4bf" },
      "predictive": { "color": "#5a6a87", "font_style": "italic" },
      "preproc": { "color": "#b477cf" },
      "primary": { "color": "#acb2be" },
      "property": { "color": "#d07277" },
      "punctuation": { "color": "#acb2be" },
      "punctuation.bracket": { "color": "#b2b9c6" },
      "punctuation.delimiter": { "color": "#b2b9c6" },
      "punctuation.list_marker": { "color": "#d07277" },
      "punctuation.special": { "color": "#b1574b" },
      "string": { "color": "#a1c181" },
      "string.escape": { "color": "#878e98" },
      "string.regex": { "color": "#bf956a" },
      "string.special": { "color": "#bf956a" },
      "string.special.symbol": { "color": "#bf956a" },
      "tag": { "color": "#74ade8" },
      "text.literal": { "color": "#a1c181" },
      "text.code.span": { "color": "#a1c181" },
      "title": { "color": "#d07277", "font_weight": 400 },
      "type": { "color": "#6eb4bf" },
      "variable": { "color": "#acb2be" },
      "variable.special": { "color": "#bf956a" },
      "variant": { "color": "#73ade9" }
    }
  }
}"##;

/// Loads the UI and buffer fonts, installs the One Dark palette and points
/// gpui-component's theme at it. Call after `gpui_kit::init`.
pub fn init(cx: &mut App) {
    cx.text_system()
        .add_fonts(vec![
            Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf").as_slice()),
            Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf").as_slice()),
            Cow::Borrowed(include_bytes!("../assets/fonts/Lilex-Regular.ttf").as_slice()),
            Cow::Borrowed(include_bytes!("../assets/fonts/Lilex-Bold.ttf").as_slice()),
            Cow::Borrowed(include_bytes!("../assets/fonts/Lilex-Italic.ttf").as_slice()),
            Cow::Borrowed(include_bytes!("../assets/fonts/Lilex-BoldItalic.ttf").as_slice()),
        ])
        .expect("the bundled IBM Plex Sans and Lilex fonts load");
    cx.set_global(ThemeColors::one_dark());

    let config: ThemeConfig = serde_json::from_str(COMPONENT_THEME).expect("the bundled One Dark theme parses");
    Theme::global_mut(cx).dark_theme = Rc::new(config);
    Theme::change(ThemeMode::Dark, None, cx);
    no_auto_pairs(cx);
}

/// The languages the app's editors use (card and other TOML, lore
/// Markdown, JSON, plain text): typing `"`, `(`, `[` or `{` writes just
/// that character, never its closing pair too. The editor's own default
/// pairs them.
pub const UNPAIRED_LANGUAGES: [&str; 6] = ["toml", "markdown", "md", "json", "text", ""];

fn no_auto_pairs(cx: &mut App) {
    use gpui_kit::base::input::language_config::LanguageConfig;
    for language in UNPAIRED_LANGUAGES {
        let config = LanguageConfig::default().auto_closing_pairs([]);
        gpui_kit::component::input::set_language_config(language, config, cx);
    }
}
