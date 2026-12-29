//! What the Draft Lobby ([`super::lobby`]) sets up: where the packs come
//! from and who drafts against you. The set decides the source ([`sources`]): its one
//! booster file, a choice among several, or with none all its print runs
//! as one pile. The opponents are LLM bots, one model for all seven
//! ([`DraftView::bots`]), or Non-LLM bots.
use super::lobby::label;
use super::pages::{button, note, row};
use super::*;
use crate::agent::models::{self, Available, Choice, Engine};
use card::draft::supply::ALL_RUNS;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::{Sizable as _, menu::PopupMenu};

/// Where the set at `root` deals drafts from, best first: each booster
/// file (`boosters/*.toml`), proper rarity slots; with none, all its print
/// runs shuffled together ([`ALL_RUNS`]); nothing without print runs. A
/// single print run is never offered on its own.
pub(super) fn sources(root: &Path) -> Vec<(String, bool)> {
    if root.as_os_str().is_empty() {
        return vec![];
    }
    let boosters = card::print_run::booster_files(root);
    if !boosters.is_empty() {
        return boosters.into_iter().map(|name| (name, true)).collect();
    }
    match card::print_run::runs(root).is_empty() {
        true => vec![],
        false => vec![(ALL_RUNS.to_owned(), false)],
    }
}

/// The opponents' labels, as the lobby and the docs say them.
pub(crate) const LLM_BOTS: &str = "LLM bots";
pub(crate) const NON_LLM_BOTS: &str = "Non-LLM bots";
/// Why LLM bots can't play.
pub(super) const NO_AI: &str = "LLM bots need an AI, and neither Codex nor Claude is set up.";

/// A model the bots may use, as the menu lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct BotModel {
    pub engine: Engine,
    /// As the CLI takes it; `""` for Codex's default.
    pub id: String,
    pub label: String,
    pub checked: bool,
}

/// The models the connected CLIs offer, as the agent panel's model menu
/// lists them ([`models::entries`]), `current` ticked; none from the
/// built-in helper.
pub(super) fn bot_models(available: &Available, current: Option<&Choice>) -> Vec<BotModel> {
    let mut out = Vec::new();
    for (engine, list) in &available.engines {
        let engine = *engine;
        if engine == Engine::Stub {
            continue;
        }
        let default = available.default_model(engine).map(str::to_owned).or_else(|| match engine {
            Engine::Codex => models::codex_default_model(),
            _ => None,
        });
        for model in models::entries(engine, list, default.as_deref()) {
            let checked = current.is_some_and(|choice| {
                choice.engine == engine
                    && (choice.model == model.id || (model.id.is_empty() && Some(&choice.model) == default.as_ref()))
            });
            out.push(BotModel { engine, id: model.id, label: model.label, checked });
        }
    }
    out
}

impl DraftView {
    /// The bots' model for a new event: `default` (the agent's, as
    /// [`bots::configured`] resolves it) plays as LLM bots when there is
    /// one; without a connected CLI, Non-LLM bots.
    pub(super) fn set_bots(&mut self, default: Option<Choice>) {
        self.local = default.is_none();
        self.bots = default;
        // Default and Standard: the bots' requests as they always were.
        self.bot_effort.clear();
        self.bot_speed = Default::default();
    }

    /// Why LLM bots are grayed out, with the way to Set Up AI (in an
    /// editor window) and what plays meanwhile.
    pub(super) fn set_up_ai(&self, cx: &Context<Self>) -> Div {
        row().gap_1().child(note(format!("{NO_AI} The {NON_LLM_BOTS} need none."), cx)).child(
            button(cx, "set-up-ai", "Set Up AI…", false, |v, cx| {
                v.editor(EditorTask::SetUpAi, cx);
                Ok(())
            })
            .test_support(),
        )
    }

    /// LLM bots with their model menu, and Non-LLM bots.
    pub(super) fn opponents(&self, cx: &Context<Self>) -> Div {
        let mut choices = row().child(label("Opponents"));
        match self.bots.clone() {
            Some(choice) => {
                choices = choices.child(
                    button(cx, "llm-bots", LLM_BOTS, !self.local, |v, _| {
                        v.local = false;
                        Ok(())
                    })
                    .test_support(),
                );
                let this = cx.entity().downgrade();
                choices = choices.child(model_menu("bots-model", &choice, move |choice, cx| {
                    this.update(cx, |v, cx| {
                        v.bots = Some(choice);
                        v.local = false;
                        v.fit_bot_options();
                        cx.notify();
                    })
                    .ok();
                }));
                choices = choices.children(self.bot_option_menus(cx));
            }
            None => choices = choices.child(unavailable("llm-bots", LLM_BOTS, NO_AI, cx)),
        }
        choices.child(
            button(cx, "non-llm-bots", NON_LLM_BOTS, self.local, |v, _| {
                v.local = true;
                Ok(())
            })
            .test_support(),
        )
    }

    pub(super) fn start_label(&self) -> &'static str {
        match (self.local, self.format) {
            _ if self.dealing() => "Dealing…",
            (_, Format::Sealed) => "Open sealed pool →",
            (_, Format::Arena) => "Start Arena →",
            (true, Format::Booster) => "Start draft →",
            (false, Format::Booster) => "Start LLM draft →",
        }
    }
}

/// The models to list: as last asked of the CLIs ([`DraftView::new`]
/// asks them), else the curated lists of those installed.
pub(super) fn listed_models() -> Available {
    models::cached().unwrap_or_else(|| {
        let codex = crate::agent::codex_cli::find_codex().is_some();
        let claude = crate::agent::claude_cli::find_claude().is_some();
        Available::fallback(codex, claude)
    })
}

/// The bots' model menu, `current` shown and ticked: each connected CLI's
/// heading and its models, as the agent panel lists them, and no effort
/// or other setting. `pick` gets the model picked. The draft's LLM bots
/// and the game table's LLM bot use it.
pub(crate) fn model_menu(
    id: &'static str,
    current: &Choice,
    pick: impl Fn(Choice, &mut App) + 'static,
) -> impl IntoElement {
    let entries = bot_models(&listed_models(), Some(current));
    let pick = std::rc::Rc::new(pick);
    Button::new(id)
        .label(current.label(None))
        .ghost()
        .xsmall()
        .dropdown_caret(true)
        .dropdown_menu(move |menu, _, _| model_items(menu, &entries, pick.clone()))
}

/// What a model menu's item does when chosen.
type Pick = std::rc::Rc<dyn Fn(Choice, &mut App)>;

fn model_items(mut menu: PopupMenu, entries: &[BotModel], pick: Pick) -> PopupMenu {
    let mut engine = None;
    for entry in entries {
        if engine != Some(entry.engine) {
            if engine.is_some() {
                menu = menu.separator();
            }
            engine = Some(entry.engine);
            menu = menu.label(entry.engine.label());
        }
        let (pick, picked, id) = (pick.clone(), entry.engine, entry.id.clone());
        let selector = format!("bots-model-{}", entry.label);
        let item = crate::dropdown::tagged_choice(entry.label.clone(), entry.checked, move || selector.clone());
        menu = menu.item(item.on_click(move |_, _, cx| {
            if let Some(choice) = bots::picked(picked, &id) {
                pick(choice, cx);
            }
        }));
    }
    menu.max_h(px(420.)).scrollable(true)
}
