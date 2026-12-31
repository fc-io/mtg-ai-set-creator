//! Without an AI: which actions can't run, and the one look they get.
//!
//! [`AiOff::compute`] decides, from the agent and art backends picked from
//! the settings and what is installed ([`crate::agent::choose_backend`],
//! [`crate::art::choose_backend`], [`crate::setup::found`]), whether text
//! AI and image generation are off; [`off`] is that for the app as it is.
//! An action that needs one stays where it is, dimmed, marked ✦, with a
//! few words' tooltip ([`hint`]); a click opens Settings ▸ AI's Set Up AI
//! page ([`lock`]). The menus gray it out and the palette adds
//! [`PALETTE_SUFFIX`] ([`crate::commands::Command::needs`]).

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;

use crate::theme;
use crate::workspace::SetUpAi;

/// What an action needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// A language model: the Codex or Claude CLI.
    Text,
    /// An image backend (not the placeholder).
    Image,
    /// Both (Art Prompt + Art).
    Both,
}

/// What is off. The default, nothing, is also what a window that hasn't
/// picked its backends yet sees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiOff {
    pub text: bool,
    pub image: bool,
}

pub const TEXT_HINT: &str = "Needs an AI — Set Up AI…";
pub const IMAGE_HINT: &str = "No image provider. Open Settings ▸ AI.";
/// After a command's name in the palette and its menu item.
pub const PALETTE_SUFFIX: &str = " (needs AI)";

impl AiOff {
    /// From the agent backend's name (`None`: not picked yet), what the
    /// CLIs were found to be ([`crate::setup::ai_line`]: Codex installed
    /// but signed out can't answer) and the art backend's name.
    pub fn compute(agent: Option<&str>, report: Option<&crate::settings::detect::Report>, art: Option<&str>) -> AiOff {
        AiOff {
            text: agent.is_some_and(|name| crate::setup::ai_line(Some(name), report).is_none()),
            image: art.is_some_and(|name| name == crate::art::placeholder::NAME),
        }
    }

    /// What of `need` is off: the text AI first, as setting it up is the
    /// first step either way.
    pub fn missing(self, need: Need) -> Option<Need> {
        match need {
            Need::Text | Need::Both if self.text => Some(Need::Text),
            Need::Image | Need::Both if self.image => Some(Need::Image),
            _ => None,
        }
    }

    /// The tooltip of an action that needs `need`, if it can't run.
    pub fn hint(self, need: Need) -> Option<&'static str> {
        self.missing(need).map(|missing| if missing == Need::Image { IMAGE_HINT } else { TEXT_HINT })
    }
}

/// [`AiOff::compute`] for the app as it is.
pub fn off(cx: &App) -> AiOff {
    let agent = cx.try_global::<crate::agent::AgentBackendName>().map(|name| name.0.to_string());
    let art = cx.try_global::<crate::card_tab::ArtBackendName>().map(|name| name.0.to_string());
    AiOff::compute(agent.as_deref(), crate::setup::found(cx).report.as_ref(), art.as_deref())
}

/// [`AiOff::hint`] for the app as it is.
pub fn hint(need: Need, cx: &App) -> Option<&'static str> {
    off(cx).hint(need)
}

/// Opens Set Up AI (Settings ▸ AI's page) in the window.
pub fn open_setup(window: &mut Window, cx: &mut App) {
    window.dispatch_action(Box::new(SetUpAi), cx);
}

/// An action that can't run: dimmed, `hint` as its tooltip, and a click
/// opens Set Up AI. Give it this instead of its own click handler; its
/// label should carry the ✦ (or add [`mark`]).
pub fn lock(el: Stateful<Div>, hint: &'static str) -> Stateful<Div> {
    el.opacity(0.5).cursor_pointer().tooltip(move |window, cx| Tooltip::new(hint).build(window, cx)).on_click(
        |_, window, cx| {
            cx.stop_propagation();
            open_setup(window, cx);
        },
    )
}

/// `el` with `on_click` when `need` is there, else [`lock`]ed.
pub fn gate(
    el: Stateful<Div>,
    need: Need,
    cx: &App,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    match hint(need, cx) {
        Some(hint) => lock(el, hint),
        None => el.on_click(on_click),
    }
}

/// The small "✦ AI" mark at the end of a locked row whose label has no ✦
/// (id `ai-mark`, within its row).
pub fn mark(cx: &App) -> impl IntoElement + use<> {
    let colors = theme::colors(cx);
    div()
        .id("ai-mark")
        .flex_none()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text_placeholder)
        .child("✦ AI")
        .test_support()
}

/// "AI off" for the status bar and the agent panel: a small link to Set
/// Up AI, when the text AI is off.
pub fn off_link(id: impl Into<ElementId>, cx: &App) -> Option<Stateful<Div>> {
    if !off(cx).text {
        return None;
    }
    let colors = theme::colors(cx);
    Some(
        div()
            .id(id.into())
            .flex_none()
            .px_1p5()
            .rounded(px(4.))
            .whitespace_nowrap()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_placeholder)
            .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
            .cursor_pointer()
            .tooltip(|window, cx| Tooltip::new("Set Up AI…").build(window, cx))
            .on_click(|_, window, cx| open_setup(window, cx))
            .child("✦ AI off"),
    )
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::{AiOff, IMAGE_HINT, Need, TEXT_HINT, hint, off};
    use crate::settings::detect::Found as Line;
    use crate::settings::detect::Report;

    const CODEX: &str = "Codex CLI · default";

    fn report(codex_signed_in: bool) -> Report {
        Report { codex: Some(Line { ok: codex_signed_in, text: String::new() }), claude: None, mflux: None }
    }

    #[test]
    fn off_follows_the_backends_and_what_was_found() {
        let stub = Some(crate::agent::stub::NAME);
        let placeholder = Some(crate::art::placeholder::NAME);
        assert_eq!(AiOff::compute(stub, None, placeholder), AiOff { text: true, image: true });
        assert_eq!(AiOff::compute(Some(CODEX), Some(&report(true)), placeholder), AiOff { text: false, image: true });
        assert_eq!(AiOff::compute(Some("Claude CLI · sonnet"), None, Some("OpenAI")), AiOff::default());
        // Codex installed but signed out can't answer.
        assert!(AiOff::compute(Some(CODEX), Some(&report(false)), Some("OpenAI")).text);
        // Not picked yet: nothing locked.
        assert_eq!(AiOff::compute(None, None, None), AiOff::default());
    }

    #[test]
    fn hints_name_what_is_missing_text_first() {
        let none = AiOff { text: true, image: true };
        assert_eq!(none.hint(Need::Text), Some(TEXT_HINT));
        assert_eq!(none.hint(Need::Image), Some(IMAGE_HINT));
        assert_eq!(none.hint(Need::Both), Some(TEXT_HINT));
        let text_only = AiOff { text: false, image: true };
        assert_eq!(text_only.hint(Need::Text), None);
        assert_eq!(text_only.hint(Need::Both), Some(IMAGE_HINT));
        assert_eq!(AiOff::default().hint(Need::Both), None);
        for hint in [TEXT_HINT, IMAGE_HINT] {
            assert!(hint.split_whitespace().count() <= 7, "a few words: {hint}");
        }
    }

    /// The backends the settings pick: `stub` and `placeholder` are AI off
    /// whatever is installed.
    #[test]
    fn the_settings_pick_what_is_off() {
        let agent = crate::agent::stub::StubBackend;
        let art = crate::art::placeholder::PlaceholderBackend;
        use crate::agent::AgentBackend as _;
        use crate::art::ArtBackend as _;
        assert_eq!(AiOff::compute(Some(agent.name()), None, Some(art.name())), AiOff { text: true, image: true });
    }

    /// Every window reads the same answer from the same globals.
    #[gpui_kit::test]
    fn off_reads_the_apps_backends(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert_eq!(off(cx), AiOff::default());
            cx.set_global(crate::agent::AgentBackendName(crate::agent::stub::NAME.into()));
            cx.set_global(crate::card_tab::ArtBackendName("OpenAI".into()));
            assert_eq!(off(cx), AiOff { text: true, image: false });
            assert_eq!(hint(Need::Image, cx), None);
            assert_eq!(hint(Need::Both, cx), Some(TEXT_HINT));
        });
    }
}
