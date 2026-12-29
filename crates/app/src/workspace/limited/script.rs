//! Screenshot steps on Limited's tabs (`limited:<command>`,
//! [`crate::screenshot`]): `lobby=<code>`, `pick-order=<code>`,
//! `analytics=<code>`, `games=<code>`, `event=<code>` (its latest event;
//! `event=<code>:1` the one before), `view=<name>` (the active event's
//! `draft`, `deck`, `results` or `replay`), `build=<code>:<n>` (that build
//! of its latest event), `step=<step>` (a `draft:` step on the active page),
//! `commands` (`⌘⇧K`), `add=<code>` (a set Play Mode knows),
//! `ask=<message>` (the agent; `_` for a space), `remove=<code>`, `expand=<code>` (its folder, Events and Active Games),
//! `fold=<code>`, `split`, `ask-add` and, on the game or lobby in the active
//! tab, `game=<step>` (a `game:` one: `game=quick`, `game=mid`).
use anyhow::{Context as _, Result, bail};

use super::super::pane_group::SplitDirection;
use super::*;

impl Workspace {
    /// A step on the game or Game Lobby in the active tab.
    pub(crate) fn script_game(&mut self, command: &str, cx: &mut Context<Self>) {
        match self.active_item().cloned() {
            Some(TabItem::Games(games)) => games.update(cx, |games, cx| games.script(command, cx)),
            _ => eprintln!("screenshot: game step {command}: no game's tab"),
        }
    }

    pub(crate) fn script_limited(&mut self, command: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(err) = self.limited_step(command, window, cx) {
            eprintln!("screenshot: limited:{command}: {err:#}");
        }
        cx.notify();
    }

    fn limited_step(&mut self, command: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let (name, code) = command.split_once('=').unwrap_or((command, ""));
        match name {
            "split" => {
                self.split(SplitDirection::Right, window, cx);
                return Ok(());
            }
            "commands" => {
                window.dispatch_action(Box::new(ToggleCardSidebar), cx);
                return Ok(());
            }
            "step" => {
                let page = match self.active_item() {
                    Some(TabItem::Limited(page)) => page.read(cx).view().cloned(),
                    _ => None,
                };
                page.context("No page is open.")?.update(cx, |view, cx| view.screenshot_draft(code, cx));
                return Ok(());
            }
            "view" => {
                use crate::draft_view::EventView;
                let view = match code {
                    "draft" => EventView::Draft,
                    "deck" => EventView::Deck,
                    "results" => EventView::Results,
                    "replay" => EventView::Replay,
                    _ => bail!("no such view"),
                };
                let event = self.active_event(cx).context("No event is open.")?;
                event.update(cx, |event, cx| event.go_view(view, cx));
                return Ok(());
            }
            // A message to the agent, `_` for a space.
            "ask" => {
                let message = code.replace('_', " ");
                self.right_open = true;
                // AI prompt: limited-request
                self.agent.update(cx, |agent, cx| agent.ask(&message, window, cx));
                return Ok(());
            }
            "ask-add" => {
                self.ask_add_set(window, cx);
                return Ok(());
            }
            "game" => {
                self.script_game(code, cx);
                return Ok(());
            }
            "add" => {
                let limited = self.limited.as_ref().context("This isn't Limited.")?;
                let set = limited.known.get(code).context("No such set.")?.path.clone();
                return self.add_limited_set(&set, window, cx);
            }
            _ => {}
        }
        let (code, build) = code.split_once(':').unwrap_or((code, ""));
        let root = self.limited_sets().iter().find(|set| set.code == code).context("No such set.")?.root.clone();
        let spot = match name {
            "lobby" => Spot::Lobby,
            "pick-order" => Spot::PickOrder,
            "analytics" => Spot::Analytics,
            "games" => return self.open_set_lobby(&root, None, window, cx),
            "remove" => return self.remove_limited_set(&root, window, cx),
            "event" => {
                let back = build.parse().unwrap_or(0);
                Spot::Event(card::draft::store::ids(&root)?.into_iter().rev().nth(back).context("No such event.")?)
            }
            "build" => Spot::Build(
                card::draft::store::ids(&root)?.pop().context("It has no events.")?,
                build.parse().context("build=<code>:<n>")?,
            ),
            "expand" => {
                let games = root.join(card::play::ACTIVE_GAMES);
                self.expanded.extend([root.clone(), Spot::Events.path(&root), games]);
                return Ok(());
            }
            "fold" => {
                self.expanded.remove(&root);
                return Ok(());
            }
            _ => bail!("no such step"),
        };
        self.open_path(spot.path(&root), window, cx);
        Ok(())
    }
}
