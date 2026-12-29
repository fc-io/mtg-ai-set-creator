//! Screenshot steps on Limited's tabs (`limited:<command>`,
//! [`crate::screenshot`]): `lobby=<code>`, `pick-order=<code>`,
//! `analytics=<code>`, `games=<code>`, `event=<code>` (its latest event),
//! `add=<code>` (a set Play Mode knows), `remove=<code>`, `expand=<code>`
//! (its folder, Events and Active Games), `fold=<code>`, `split`, `ask-add`
//! and, on the game or lobby in the active tab, `game=<step>` (a `game:` one:
//! `game=quick`, `game=mid`).
use anyhow::{Context as _, Result, bail};

use super::super::pane_group::SplitDirection;
use super::*;

impl Workspace {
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
            "ask-add" => {
                self.ask_add_set(window, cx);
                return Ok(());
            }
            "game" => {
                let Some(TabItem::Games(games)) = self.active_item().cloned() else { bail!("No game's tab.") };
                games.update(cx, |games, cx| games.script(code, cx));
                return Ok(());
            }
            "add" => {
                let limited = self.limited.as_ref().context("This isn't Limited.")?;
                let set = limited.known.get(code).context("No such set.")?.path.clone();
                return self.add_limited_set(&set, window, cx);
            }
            _ => {}
        }
        let root = self.limited_sets().iter().find(|set| set.code == code).context("No such set.")?.root.clone();
        let spot = match name {
            "lobby" => Spot::Lobby,
            "pick-order" => Spot::PickOrder,
            "analytics" => Spot::Analytics,
            "games" => return self.open_set_lobby(&root, None, window, cx),
            "remove" => return self.remove_limited_set(&root, window, cx),
            "event" => Spot::Event(card::draft::store::ids(&root)?.pop().context("It has no events.")?),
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
