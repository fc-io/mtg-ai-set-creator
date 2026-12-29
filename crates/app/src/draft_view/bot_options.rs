//! The Draft Lobby's pickers beside the LLM bots' model: the thinking level
//! (the agent's reasoning effort, [`models::EFFORTS`]) and the speed
//! ([`Speed`]), each offering only what the model's CLI says it has
//! ([`model_options::offer`]). Default and Standard keep the bots'
//! requests as they were: no flag of their own.
use super::*;
use crate::agent::model_options::{self, Offer, Speed};
use crate::agent::models::{self, Available, Choice};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::{Disableable as _, Sizable as _};

/// A thinking level or speed to pick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    /// `""` for Default; a speed's id.
    pub id: String,
    pub label: String,
    pub checked: bool,
}

/// The thinking menu: Default (what the bots use without a pick, as the
/// agent's effort setting or the CLI's default names it), then the
/// levels `offer` has, `picked` ticked.
pub(super) fn effort_entries(choice: &Choice, available: &Available, offer: &Offer, picked: &str) -> Vec<Entry> {
    let default = match models::effort_setting() {
        effort if effort.is_empty() => models::default_effort_label(choice.engine, available.codex_effort.as_deref()),
        effort => format!("{effort} (your agent setting)"),
    };
    std::iter::once((String::new(), format!("Default: {default}")))
        .chain(offer.efforts.iter().map(|effort| (effort.clone(), effort.clone())))
        .map(|(id, label)| Entry { checked: id == picked, id, label })
        .collect()
}

/// The speed menu: Standard, then the tiers `offer` has, `picked` ticked.
pub(super) fn speed_entries(offer: &Offer, picked: Speed) -> Vec<Entry> {
    std::iter::once(Speed::Standard)
        .chain(offer.tiers.iter().map(|tier| tier.speed))
        .map(|speed| {
            let label = match speed {
                Speed::Standard => "Standard".to_owned(),
                Speed::Fast if offer.tier(speed).is_some_and(|tier| tier.value == "on") => {
                    format!("Fast ({})", model_options::EXTRA_USAGE)
                }
                speed => speed.label().to_owned(),
            };
            Entry { id: speed.id().to_owned(), label, checked: speed == picked }
        })
        .collect()
}

impl DraftView {
    /// What the pickers know of the models: the test's or screenshot's,
    /// else as last asked of the CLIs.
    pub(super) fn known_models(&self) -> Available {
        self.models.clone().unwrap_or_else(super::setup::listed_models)
    }

    /// What the pickers offer for the bots' model now.
    pub(super) fn bot_offer(&self) -> Option<Offer> {
        Some(model_options::offer(&self.known_models(), self.bots.as_ref()?))
    }

    /// Back to Default and Standard where the model (just picked) lacks
    /// the level or speed that was picked.
    pub(super) fn fit_bot_options(&mut self) {
        let Some(offer) = self.bot_offer() else {
            (self.bot_effort, self.bot_speed) = (String::new(), Speed::Standard);
            return;
        };
        if !offer.efforts.contains(&self.bot_effort) {
            self.bot_effort.clear();
        }
        if offer.tier(self.bot_speed).is_none() {
            self.bot_speed = Speed::Standard;
        }
    }

    /// The thinking and speed pickers for LLM bots.
    pub(super) fn bot_option_menus(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let (Some(choice), Some(offer)) = (self.bots.clone(), self.bot_offer()) else { return Vec::new() };
        let this = cx.entity().downgrade();
        let mut out = Vec::new();
        let efforts = effort_entries(&choice, &self.known_models(), &offer, &self.bot_effort);
        let shown = if self.bot_effort.is_empty() { "Default" } else { self.bot_effort.as_str() };
        let thinking = Button::new("bots-thinking").label(format!("Thinking: {shown}")).ghost().xsmall();
        let thinking = match &offer.effort_note {
            Some(why) => thinking.disabled(true).tooltip(why.clone()).into_any_element(),
            None => {
                let tip = "How long the bots think before each pick and build. Higher levels are slower \
                           and use more of your plan.";
                let this = this.clone();
                thinking
                    .dropdown_caret(true)
                    .tooltip(tip)
                    .dropdown_menu(move |mut menu, _, _| {
                        menu = menu.label("Thinking level");
                        for entry in &efforts {
                            let (this, id) = (this.clone(), entry.id.clone());
                            let selector = format!("bots-thinking-{}", if id.is_empty() { "default" } else { &id });
                            let item = crate::dropdown::tagged_choice(entry.label.clone(), entry.checked, move || {
                                selector.clone()
                            });
                            menu = menu.item(item.on_click(move |_, _, cx| {
                                this.update(cx, |v, cx| {
                                    v.bot_effort = id.clone();
                                    cx.notify();
                                })
                                .ok();
                            }));
                        }
                        menu
                    })
                    .into_any_element()
            }
        };
        out.push(div().debug_selector(|| "bots-thinking".into()).child(thinking).into_any_element());
        let speeds = speed_entries(&offer, self.bot_speed);
        let speed = Button::new("bots-speed").label(format!("Speed: {}", self.bot_speed.label())).ghost().xsmall();
        let tip = format!("Standard: the usual speed.\n{}", offer.speed_note);
        let speed = if offer.tiers.is_empty() {
            speed.disabled(true).tooltip(tip).into_any_element()
        } else {
            speed
                .dropdown_caret(true)
                .tooltip(tip)
                .dropdown_menu(move |mut menu, _, _| {
                    menu = menu.label("Speed");
                    for entry in &speeds {
                        let (this, picked) = (this.clone(), Speed::from_id(&entry.id).unwrap_or_default());
                        let selector = format!("bots-speed-{}", entry.id);
                        let item = crate::dropdown::tagged_choice(entry.label.clone(), entry.checked, move || {
                            selector.clone()
                        });
                        menu = menu.item(item.on_click(move |_, _, cx| {
                            this.update(cx, |v, cx| {
                                v.bot_speed = picked;
                                cx.notify();
                            })
                            .ok();
                        }));
                    }
                    menu
                })
                .into_any_element()
        };
        out.push(div().debug_selector(|| "bots-speed".into()).child(speed).into_any_element());
        out
    }

    /// The `play:bots-demo=<key>` screenshot step: LLM bots on the model
    /// `key` names (`codex:gpt-quick`), knowing [`demo_models`], with no
    /// CLI asked.
    #[cfg(feature = "screenshot")]
    pub(super) fn screenshot_bots_demo(&mut self, key: &str) {
        self.models = Some(demo_models());
        self.set_bots(Choice::parse(key));
    }
}

/// What the CLIs might say, without asking any: for tests and the
/// `play:bots-demo` screenshot step. `gpt-quick` has Fast, `gpt-slow`
/// nothing faster; Claude's `claude-opus-5-5` has fast mode.
#[cfg(any(test, feature = "screenshot"))]
pub(super) fn demo_models() -> Available {
    use crate::agent::models::Engine;
    const CATALOG: &str = r#"{"models": [
        {"slug": "gpt-quick", "supported_reasoning_levels": [{"effort": "low"}, {"effort": "high"}],
         "service_tiers": [{"id": "priority", "name": "Fast", "description": "2x speed, increased usage"}]},
        {"slug": "gpt-slow", "supported_reasoning_levels": [{"effort": "medium"}], "service_tiers": []}]}"#;
    let mut available = Available::fallback(true, true);
    available.engines[0].1 = crate::agent::models::codex_from_catalog(CATALOG);
    let options = model_options::codex_catalog_options(CATALOG);
    available.options = options.into_iter().map(|(id, options)| (Engine::Codex, id, options)).collect();
    available.claude_version = Some(model_options::CLAUDE_FAST_MODE_SINCE);
    available.claude_fast = vec!["claude-opus-5-5".into()];
    available
}

#[cfg(test)]
#[path = "bot_options_tests.rs"]
mod tests;
