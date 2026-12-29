//! Getting started: connecting an AI (the Codex or Claude CLI, API keys,
//! mflux) and GitHub. The empty center shows a welcome with a card for each
//! ([`welcome`]) until both are done, and always while no AI is connected;
//! each card opens a page in a tab ([`SetupView`]: [`ai_page`],
//! [`github_page`]) with the steps, what was found and buttons that set the
//! backend. Nothing here installs anything: it shows the commands and opens
//! Terminal. Help ▸ Set Up AI… / Set Up GitHub… open the pages too.

mod ai_page;
mod github_page;
mod page;
#[cfg(test)]
mod tests;
pub mod welcome;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use gpui_kit::*;

use crate::settings::detect::{self, Report};
use crate::settings::{self, Key, watch};

/// The tab's path: no file, a name of its own in `.mtg/`.
pub const TAB_FILE: &str = ".mtg/setup";

/// Which page the tab shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupPage {
    Ai,
    GitHub,
}

impl SetupPage {
    pub fn title(self) -> &'static str {
        match self {
            SetupPage::Ai => "Connect an AI",
            SetupPage::GitHub => "Connect GitHub",
        }
    }
}

/// How the empty center's welcome shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Welcome {
    /// Both cards, each with its reason, or its status once done.
    Full,
    /// One line of status and a "Set up…" link.
    Collapsed,
}

/// The welcome's state: full on the first launch and whenever the AI or
/// GitHub isn't connected yet, else collapsed.
pub fn welcome_state(ai: bool, github: bool, first_launch: bool) -> Welcome {
    if ai && github && !first_launch { Welcome::Collapsed } else { Welcome::Full }
}

/// Whether the agent panel shows "No AI connected" (and its stub replies
/// a link here): the backend in use is the stub.
pub fn show_agent_banner(backend_name: &str) -> bool {
    backend_name == crate::agent::stub::NAME
}

static FIRST_LAUNCH: OnceLock<bool> = OnceLock::new();

/// Notes whether this is the app's first launch (no set opened before),
/// before the window opens and adds the set to the recent list.
pub fn note_launch() {
    FIRST_LAUNCH.get_or_init(|| crate::recent::RecentSets::load().sets.is_empty());
}

pub fn first_launch() -> bool {
    FIRST_LAUNCH.get().copied().unwrap_or(false)
}

/// What is installed, once looked up ([`refresh`]); the welcome and the
/// pages read it.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub report: Option<Report>,
    pub checking: bool,
}

impl Global for Found {}

pub fn found(cx: &App) -> Found {
    cx.try_global::<Found>().cloned().unwrap_or_default()
}

/// A live refresh failure is more recent than the cached login check.
/// Don't show a green tick until the next check (also run after login).
pub(crate) fn codex_needs_login(cx: &mut App) {
    let mut state = found(cx);
    if let Some(codex) = state.report.as_mut().and_then(|report| report.codex.as_mut()).filter(|c| c.ok) {
        codex.ok = false;
        codex.text = "Codex needs a new sign-in. Choose Reconnect Codex in the agent chat.".into();
        cx.set_global(state);
        cx.refresh_windows();
    }
}

/// Looks for the CLIs and mflux again, in the background.
pub fn refresh(cx: &mut App) {
    if found(cx).checking {
        return;
    }
    let report = found(cx).report;
    cx.set_global(Found { report, checking: true });
    let task = cx.background_spawn(async { detect::detect() });
    cx.spawn(async move |cx| {
        let report = task.await;
        cx.update(|cx| {
            cx.set_global(Found { report: Some(report), checking: false });
            cx.refresh_windows();
        });
    })
    .detach();
}

/// The agent backend in use, unless it is the stub.
pub fn connected_agent(cx: &App) -> Option<SharedString> {
    let name = cx.try_global::<crate::agent::AgentBackendName>()?.0.clone();
    (!show_agent_banner(&name)).then_some(name)
}

/// The welcome's AI status ("Codex CLI · signed in"), if an AI is
/// connected: a backend other than the stub, and for Codex, signed in.
pub fn ai_line(backend: Option<&str>, report: Option<&Report>) -> Option<String> {
    let backend = backend.filter(|name| !show_agent_banner(name))?;
    let tool = backend.split(" · ").next().unwrap_or(backend);
    if tool.starts_with("Codex") {
        return match report.and_then(|report| report.codex.as_ref()) {
            Some(found) if !found.ok => None,
            Some(_) => Some(format!("{tool} · signed in")),
            None => Some(tool.to_string()),
        };
    }
    Some(tool.to_string())
}

/// [`ai_line`] for the app as it is.
pub fn ai_status(cx: &App) -> Option<String> {
    let backend = cx.try_global::<crate::agent::AgentBackendName>().map(|name| name.0.to_string());
    ai_line(backend.as_deref(), found(cx).report.as_ref())
}

/// One way to connect, on the AI page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiOption {
    Codex,
    Claude,
    ApiKeys,
    Mflux,
}

impl AiOption {
    pub const ALL: [AiOption; 4] = [AiOption::Codex, AiOption::Claude, AiOption::ApiKeys, AiOption::Mflux];

    pub fn title(self) -> &'static str {
        match self {
            AiOption::Codex => "Codex CLI (ChatGPT)",
            AiOption::Claude => "Claude Code CLI",
            AiOption::ApiKeys => "API keys for art (OpenAI or fal.ai)",
            AiOption::Mflux => "mflux: free art on this Mac",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            AiOption::Codex => {
                "Suggested. Uses your ChatGPT plan, with no API key: the agent writes and edits cards, and Codex \
                 draws art with its image tool."
            }
            AiOption::Claude => "Uses your Claude plan (Pro or Max) or an Anthropic key for the agent.",
            AiOption::ApiKeys => "Pay per image: OpenAI's Images API or fal.ai's FLUX. Art only, not the agent.",
            AiOption::Mflux => "FLUX on Apple silicon, offline and free; slower, and art only.",
        }
    }

    /// The steps, in order.
    pub fn steps(self) -> &'static [&'static str] {
        match self {
            AiOption::Codex => &[
                "Install it in Terminal: npm install -g @openai/codex (or brew install codex)",
                "Sign in with your ChatGPT account: codex login",
                "For art, turn on image generation: codex features enable image_generation",
            ],
            AiOption::Claude => {
                &["Install it in Terminal: npm install -g @anthropic-ai/claude-code", "Run claude once and sign in"]
            }
            AiOption::ApiKeys => &[
                "Make a key at platform.openai.com/api-keys or fal.ai/dashboard/keys",
                "Paste it in Settings ▸ Art (kept in the Keychain)",
            ],
            AiOption::Mflux => &["Install uv (brew install uv), then: uv tool install mflux"],
        }
    }

    /// The command "Copy install command" copies.
    pub fn install_command(self) -> Option<&'static str> {
        match self {
            AiOption::Codex => Some("npm install -g @openai/codex && codex login"),
            AiOption::Claude => Some("npm install -g @anthropic-ai/claude-code && claude"),
            AiOption::ApiKeys => None,
            AiOption::Mflux => Some("uv tool install mflux"),
        }
    }

    /// The settings "Use this" writes, with these keys set (OpenAI's and
    /// fal.ai's).
    pub fn use_settings(self, (openai, fal): (bool, bool)) -> Vec<(Key, &'static str)> {
        match self {
            AiOption::Codex => vec![(Key::AgentBackend, "codex"), (Key::ArtBackend, "codex")],
            AiOption::Claude => vec![(Key::AgentBackend, "claude")],
            AiOption::ApiKeys => vec![(Key::ArtBackend, if fal && !openai { "fal" } else { "openai" })],
            AiOption::Mflux => vec![(Key::ArtBackend, "mflux")],
        }
    }

    /// What was found for it: whether it can be used, and the line.
    pub fn status(self, report: Option<&Report>, keys: (bool, bool)) -> Option<(bool, String)> {
        let line = |found: &Option<detect::Found>| found.as_ref().map(|found| (found.ok, found.text.clone()));
        match self {
            AiOption::Codex => line(&report?.codex),
            AiOption::Claude => line(&report?.claude),
            AiOption::Mflux => line(&report?.mflux),
            AiOption::ApiKeys => Some(match keys {
                (false, false) => (false, "No key set".into()),
                (openai, fal) => {
                    let names: Vec<_> = [(openai, "OpenAI"), (fal, "fal.ai")]
                        .into_iter()
                        .filter(|(on, _)| *on)
                        .map(|(_, n)| n)
                        .collect();
                    (true, format!("{} key set", names.join(" and ")))
                }
            }),
        }
    }

    /// Whether the settings already pick it.
    pub fn in_use(self) -> bool {
        let agent = settings::get(Key::AgentBackend);
        let art = settings::get(Key::ArtBackend);
        match self {
            AiOption::Codex => agent == "codex" || art == "codex",
            AiOption::Claude => agent == "claude",
            AiOption::ApiKeys => art == "openai" || art == "fal",
            AiOption::Mflux => art == "mflux",
        }
    }
}

pub enum SetupEvent {
    /// Open the Settings tab.
    OpenSettings,
    /// Open the GitHub dialog in this mode.
    GitHub(crate::github::dialog::Mode),
}

impl EventEmitter<SetupEvent> for SetupView {}

/// The setup tab: one of the pages.
pub struct SetupView {
    path: PathBuf,
    root: PathBuf,
    page: SetupPage,
    /// Whether the OpenAI and fal.ai keys are set, once looked up.
    keys: (bool, bool),
    /// The last button's message ("Copied", an error).
    note: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl SetupView {
    pub fn new(root: &Path, page: SetupPage, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![
            cx.observe_global::<Found>(|_, cx| cx.notify()),
            cx.observe_global::<watch::SettingsChanged>(|this, cx| this.check_keys(cx)),
        ];
        let view = Self {
            path: root.join(TAB_FILE),
            root: root.to_path_buf(),
            page,
            keys: (false, false),
            note: None,
            _subscriptions: subscriptions,
        };
        // Unit tests never read the Keychain.
        #[cfg(not(test))]
        let view = {
            let mut view = view;
            view.check_keys(cx);
            view
        };
        view
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn page(&self) -> SetupPage {
        self.page
    }

    pub fn set_page(&mut self, page: SetupPage, cx: &mut Context<Self>) {
        self.page = page;
        self.note = None;
        cx.notify();
    }

    /// Looks again for the CLIs, mflux and the keys.
    fn check_again(&mut self, cx: &mut Context<Self>) {
        refresh(cx);
        self.check_keys(cx);
    }

    /// Looks up the keys in the background (the Keychain may ask).
    fn check_keys(&mut self, cx: &mut Context<Self>) {
        use crate::settings::secrets::{self, Secret};
        let task = cx.background_spawn(async {
            (secrets::status(Secret::OpenAi).is_some(), secrets::status(Secret::Fal).is_some())
        });
        cx.spawn(async move |this, cx| {
            let keys = task.await;
            this.update(cx, |this, cx| {
                this.keys = keys;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Writes `option`'s settings.
    fn use_option(&mut self, option: AiOption, cx: &mut Context<Self>) {
        let mut error = None;
        for (key, value) in option.use_settings(self.keys) {
            if let Err(err) = settings::set(key, Some(value)) {
                error = Some(err.to_string());
            }
        }
        watch::changed(cx);
        self.note = Some(match error {
            Some(err) => format!("Couldn't write the settings: {err}").into(),
            None => format!("Now using {}", option.title()).into(),
        });
        cx.notify();
    }

    fn copy(&mut self, text: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
        self.note = Some(format!("Copied: {text}").into());
        cx.notify();
    }

    /// Opens Terminal (macOS) or PowerShell (Windows) to run the steps in.
    fn open_terminal(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        let result = std::process::Command::new("open").args(["-a", "Terminal"]).spawn().map(drop);
        #[cfg(windows)]
        let result = crate::find_bin::terminal().spawn().map(drop);
        #[cfg(not(any(target_os = "macos", windows)))]
        let result: std::io::Result<()> =
            Err(std::io::Error::other("open a terminal from your desktop to run the steps"));
        if let Err(err) = result {
            self.note = Some(format!("Couldn't open Terminal: {err}").into());
            cx.notify();
        }
    }
}

impl Render for SetupView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.page {
            SetupPage::Ai => self.render_ai(cx),
            SetupPage::GitHub => self.render_github(cx),
        }
    }
}
