//! `deck:` screenshot steps for the Constructed view (`crate::screenshot`,
//! `DraftView::screenshot_deck`): `deck:c:<step>` drives the view, any
//! other `deck:<step>` goes to the deck in the active tab
//! (`crate::deck_view::DeckView::script`). The view's steps:
//!
//! - `c:format=SWE/NOR`: a new format of those sets (`/`, as `,`
//!   separates steps); `c:dialog`: the New Format dialog, its sets picked
//!   (`c:dialog=SWE/NOR`);
//! - `c:deck=<folder>/<name>`: a new deck in that format, opened;
//!   `c:open=<key>`; `c:overview=<folder>`; `c:formatpage=<folder>`;
//! - `c:naming=<folder>`: the + of its decks folder (the name box);
//! - `c:split=right` (or `left`, `up`, `down`); `c:pane=<n>` makes the nth
//!   pane active; `c:toml`: the active deck's TOML;
//! - `c:add=<deck key>:<card key>:<main|side|interest>`: as the Decks
//!   menu of a card in the overview.
use super::*;
use anyhow::{Context as _, anyhow, bail};

impl ConstructedView {
    pub(crate) fn script(&mut self, command: &str, cx: &mut Context<Self>) {
        let result = match command.strip_prefix("c:") {
            Some(step) => {
                let (name, arg) = step.split_once('=').unwrap_or((step, ""));
                self.step(name, arg, cx)
            }
            None => match self.active_tab().and_then(|tab| tab.deck(cx)) {
                Some(deck) => {
                    deck.update(cx, |deck, cx| deck.script(command, cx));
                    Ok(())
                }
                None => Err(anyhow!("No deck in the active tab.")),
            },
        };
        if let Err(err) = result {
            eprintln!("screenshot: deck:{command}: {err:#}");
        }
        cx.notify();
    }

    fn step(&mut self, name: &str, arg: &str, cx: &mut Context<Self>) -> Result<()> {
        let codes =
            || arg.split(['/', '+']).map(str::trim).filter(|c| !c.is_empty()).map(str::to_owned).collect::<Vec<_>>();
        match name {
            "format" => self.new_format(&codes(), None, cx).map(drop),
            "dialog" => {
                self.dialog = Some(SetsDialog { editing: None, codes: codes() });
                Ok(())
            }
            "deck" => {
                let (folder, deck) = arg.rsplit_once('/').context("Write folder/name.")?;
                let key = self.library.new_deck(folder, deck)?;
                self.changed(cx);
                self.open_deck(&key, cx);
                Ok(())
            }
            "open" => {
                self.open_deck(arg, cx);
                Ok(())
            }
            "overview" => {
                self.open_overview(arg, cx);
                Ok(())
            }
            "formatpage" => {
                self.open_format_page(arg, cx);
                Ok(())
            }
            "naming" => {
                self.start_naming(Naming::NewDeck(arg.to_owned()), cx);
                Ok(())
            }
            "split" => {
                let direction = match arg {
                    "left" => SplitDirection::Left,
                    "up" => SplitDirection::Up,
                    "down" => SplitDirection::Down,
                    _ => SplitDirection::Right,
                };
                self.split(direction, cx);
                Ok(())
            }
            "pane" => {
                let pane = self.panes.get(arg.parse::<usize>()?).context("No such pane.")?;
                self.active_pane = pane.id;
                Ok(())
            }
            "toml" => {
                let deck = self.active_tab().and_then(|tab| tab.deck(cx)).context("No deck in the active tab.")?;
                self.flip_deck_tab(&deck, true, cx);
                Ok(())
            }
            "add" => {
                let mut parts = arg.rsplitn(2, ':');
                let part = match parts.next() {
                    Some("side") => Part::Sideboard,
                    Some("interest") => Part::Interest,
                    _ => Part::Main,
                };
                let rest = parts.next().context("Write deck:card:part.")?;
                let (deck, card) = rest.split_once(':').context("Write deck:card:part.")?;
                self.add_to_deck(deck, card, part, cx)
            }
            other => bail!("No Constructed step {other}."),
        }
    }
}
