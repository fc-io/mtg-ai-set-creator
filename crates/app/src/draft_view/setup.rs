//! New event: the format, where the packs come from and who drafts
//! against you. The set decides the source ([`sources`]): its one
//! booster file, a choice among several, or with none all its print runs
//! as one pile. The opponents are LLM bots, one model for all seven
//! ([`DraftView::bots`]), or Non-LLM bots.
use super::pages::{button, heading, note, panel, row, stack};
use super::*;
use crate::agent::models::{self, Available, Choice, Engine};
use card::draft::supply::ALL_RUNS;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::{Sizable as _, menu::PopupMenu};
use gpui_kit::prelude::FluentBuilder as _;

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

/// The opponents' labels, as the setup page and the docs say them.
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
    fn set_up_ai(&self, cx: &Context<Self>) -> Div {
        row().gap_1().child(note(format!("{NO_AI} The {NON_LLM_BOTS} need none."), cx)).child(
            button(cx, "set-up-ai", "Set Up AI…", false, |v, cx| {
                v.editor(EditorTask::SetUpAi, cx);
                Ok(())
            })
            .test_support(),
        )
    }

    /// LLM bots with their model menu, and Non-LLM bots.
    fn opponents(&self, cx: &Context<Self>) -> Div {
        let mut choices = row().child(div().w(pt(96.)).child("Opponents"));
        match self.bots.clone() {
            Some(choice) => {
                choices = choices.child(button(cx, "llm-bots", LLM_BOTS, !self.local, |v, _| {
                    v.local = false;
                    Ok(())
                }));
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

    /// A format's setup page: what that format needs, then Start. Every
    /// format: the set, where its packs come from and the deal. A pile:
    /// the pack size. Arena: the history its offers are weighted by.
    /// Booster draft: the opponents, and a guide and balance test.
    pub(super) fn setup_page(&self, cx: &Context<Self>) -> Div {
        let subtitle = if self.limited().is_some() { self.set.name.clone() } else { "No set yet".into() };
        let mut page = stack()
            .gap_3()
            .child(ui::page_heading(super::start::title(self.format), subtitle, cx))
            .child(self.set_picker(cx));
        if self.limited().is_none() {
            return page
                .child(self.no_set(cx))
                .child(self.blocked_start("Can’t start yet: there is no set to play.", cx));
        }
        let boosters: Vec<(usize, String)> =
            self.sources.iter().enumerate().filter(|(_, s)| s.1).map(|(i, s)| (i, s.0.clone())).collect();
        // One booster file is used without asking, unless it can't be: then
        // all the print runs may have been chosen in its place.
        let pile = matches!(&self.selected, Some((name, false)) if name == ALL_RUNS);
        if boosters.len() > 1 || (pile && !boosters.is_empty()) {
            let mut choices = row().child(div().w(pt(96.)).child("Boosters"));
            for (i, name) in boosters {
                let active = self.selected.as_ref().is_some_and(|s| s.1 && s.0 == name);
                // The booster file itself, not its place in a list that may change.
                let source = (name.clone(), true);
                choices = choices.child(
                    button(cx, ("source", i), name, active, move |v, _| {
                        v.selected = Some(source.clone());
                        v.prepare(v.new_seed());
                        Ok(())
                    })
                    .test_support(),
                );
            }
            if pile {
                choices = choices.child(button(cx, "source-pile", "All print runs", true, |_, _| Ok(())));
            }
            page = page.child(choices);
        }
        if self.format != Format::Arena && matches!(self.selected, Some((_, false))) {
            page = page.child(row().child(div().w(pt(96.)).child("Cards per pack")).children(
                card::draft::why::PACK_SIZES.map(|size| {
                    button(cx, ("size", size), size.to_string(), self.size == size, move |v, _| {
                        v.size = size;
                        v.prepare(v.new_seed());
                        Ok(())
                    })
                    .test_support()
                }),
            ));
        }
        if self.format == Format::Arena && self.selected.is_some() {
            let mut sampling = row().child("History for Arena offers");
            for (i, (f, label)) in [(Filter::Human, "Human"), (Filter::Llm, "LLM")].into_iter().enumerate() {
                sampling = sampling.child(
                    button(cx, ("sampling", i), label, self.sampling == f, move |v, _| {
                        v.sampling = f;
                        v.prepare(v.preview.as_ref().map(|d| d.seed));
                        Ok(())
                    })
                    .test_support(),
                );
            }
            page = page.child(stack().child(sampling).child(self.arena_settings(cx)).child(note(
                "At 100%, top Booster and Arena picks and frequent Sealed inclusions get the full history bonus. \
                 With little history, offers stay close to random. Non-LLM bots’ picks never weigh in.",
                cx,
            )));
        }
        let Some(deal) = self.preview.clone() else { return page.child(self.blocked_page(cx)) };
        let detail = match deal.format {
            Format::Booster => format!("24 packs × {} cards   ·   {} left over", deal.size(), deal.leftovers),
            Format::Sealed => {
                format!("6 packs × {} cards   ·   {} cards in your pool", deal.size(), 6 * deal.size())
            }
            Format::Arena if self.selected.is_none() => "45 rounds   ·   Original offers, unchanged".into(),
            Format::Arena if self.arena_strength == 0 => "Uniform draw   ·   All cards equally likely".into(),
            Format::Arena if deal.arena_ranked == 0 => "No matching history   ·   All cards equally likely".into(),
            Format::Arena => format!("Matching history for {} of {} cards", deal.arena_ranked, deal.cards.len()),
        };
        let mut info =
            row().child(heading(deal_title(&deal))).child(detail).child(note(format!("Seed {}", deal.seed), cx));
        if self.selected.is_some() {
            info = info.child(button(cx, "shuffle", "Reshuffle", false, |v, _| {
                v.prepare(Some(chrono::Utc::now().timestamp_micros() as u64));
                Ok(())
            }));
        }
        let runs = deal.runs.keys().cloned().collect::<Vec<_>>().join("   +   ");
        let from = match &self.selected {
            Some((_, true)) => format!("Booster file   ·   draws from {runs}"),
            _ if pile => format!(
                "All the set’s print runs as one pile, basic lands left out: {runs}. \
                 A booster file gives proper rarity slots (Print ▸ New Boosters…)."
            ),
            _ => runs,
        };
        page = page.child(panel(cx).child(info).child(note(from, cx)));
        // Only a Booster draft has opponents: the bots you pass packs to.
        // Sealed and Arena are you building a deck, nobody else.
        let bots = self.format == Format::Booster;
        if bots {
            page = page.child(self.opponents(cx));
        }
        if bots && !self.local {
            let requests = bots::requests(&deal);
            let forced =
                if deal.forced_picks_per_seat() > 0 { " (each pack’s last card is taken without one)" } else { "" };
            page = page.child(note(format!("Starting sends each opponent’s visible cards and strategy to the provider. {requests} requests including seven builds{forced}, plus any retries. Provider limits and charges may apply."), cx));
        } else if bots && self.bots.is_none() {
            page = page.child(self.set_up_ai(cx));
        } else if bots {
            page = page.child(note(
                "Non-LLM bots score cards offline by color, curve and deck fit, and explain each pick. Their picks are labeled Non-LLM.",
                cx,
            ));
        }
        if bots {
            let mut guide = row().child(div().w(pt(96.)).child("Pick order"));
            for (id, label, enabled) in
                [("guide", "Human guide · LLM breaks ties", true), ("blind", "Blind draft", false)]
            {
                guide = guide.child(
                    button(cx, id, label, self.guided == enabled, move |v, _| {
                        v.guided = enabled;
                        Ok(())
                    })
                    .test_support(),
                );
            }
            page = page.child(guide);
            let hint = if !self.guided {
                "You and the bots draft without ranks. Your picks still count toward future guides.".into()
            } else {
                match self.guide(&deal).len() {
                    0 => "No matching picks yet. This draft will help rank cards for the next one.".into(),
                    n => format!(
                        "{n} cards ranked. Use the guide on your first pick or when choosing colors. Once settled, favor deck fit."
                    ),
                }
            };
            page = page.child(note(hint, cx));
        }
        let start = self.start_label();
        page.child(note(
            "Packs, picks, strategy notes and decks are saved to drafts/ in the set repository, visible to collaborators.",
            cx,
        ))
        .child(row().child(button(cx, "start", start, true, |v, cx| v.start(cx)).test_support()))
        .when(self.format == Format::Booster && self.selected.is_some(), |el| el.child(self.batch_panel(cx)))
    }
}

/// What the setup page's deal is called: a Booster draft's packs by their
/// source ("Draft night"); Sealed's pool and Arena's offers as what they
/// are, from that source ("Sealed pool · Draft night").
pub(super) fn deal_title(deal: &Deal) -> String {
    match deal.format {
        Format::Booster => deal.name.clone(),
        Format::Sealed => format!("Sealed pool   ·   {}", deal.name),
        Format::Arena => format!("Arena offers   ·   {}", deal.name),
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
