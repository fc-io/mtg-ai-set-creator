//! `deck:` screenshot steps for Constructed (`crate::screenshot`):
//! `deck:c:<step>` drives the workspace, any other `deck:<step>` goes to
//! the deck in the active tab (`crate::deck_view::DeckView::script`). The
//! workspace's steps:
//!
//! - `c:collection=SWE/NOR`: a new collection of those sets (`/`, as `,`
//!   separates steps); `c:dialog`: the New Deck Collection dialog, its sets picked
//!   (`c:dialog=SWE/NOR`);
//! - `c:deck=<folder>/<name>`: a new deck in that collection, opened;
//!   `c:open=<key>`; `c:overview=<folder>`;
//!   `c:decks=<folder>`; `c:formatpage=<folder>`;
//! - `c:naming=<folder>`: the + of its decks folder (the name prompt);
//! - `c:split=right` (or `left`, `up`, `down`); `c:pane=<n>` makes the nth
//!   pane active; `c:toml`, `c:preview`, `c:history`, `c:review`: the active
//!   tab's view;
//! - `c:search=<words>`: the search box (`_` for spaces);
//! - `c:menu=<title>`: the menu bar's menu, open (`MTG_SCREENSHOT_MENU_BAR=1`);
//! - `c:github=share` (or `invite`, `stop`): the GitHub dialog on the active
//!   tab's collection;
//! - `c:ask=<message>`: sends the agent a message (`_` for spaces);
//! - `c:add=<deck key>:<card key>:<main|side|interest>`: as the Decks
//!   menu of a card in the overview.
use anyhow::{Context as _, Result, anyhow, bail};
use card::decks::Part;

use super::super::pane_group::SplitDirection;
use super::*;
use crate::card_tab::CardView;

impl Workspace {
    pub(crate) fn script_constructed(&mut self, command: &str, window: &mut Window, cx: &mut Context<Self>) {
        let result = match command.strip_prefix("c:") {
            Some(step) => {
                let (name, arg) = step.split_once('=').unwrap_or((step, ""));
                self.constructed_step(name, arg, window, cx)
            }
            None => match self.active_deck(cx) {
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

    fn set_active_view(&mut self, view: CardView, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let tab = self.active_card_tab().cloned().context("No deck or format.toml in the active tab.")?;
        tab.update(cx, |tab, cx| tab.set_view(view, window, cx));
        Ok(())
    }

    fn constructed_step(&mut self, name: &str, arg: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let codes =
            || arg.split(['/', '+']).map(str::trim).filter(|c| !c.is_empty()).map(str::to_owned).collect::<Vec<_>>();
        match name {
            "collection" => self.new_collection(&codes(), None, window, cx).map(drop),
            "paste" => {
                // `folder=list`, `|` for a line's end.
                let (folder, text) = arg.split_once('=').context("Write folder=list.")?;
                self.ask_paste_deck(folder, window, cx);
                let dialog = self.import_dialog().context("No dialog.")?;
                dialog.update(cx, |dialog, cx| dialog.paste(&text.replace('|', "\n"), window, cx));
                Ok(())
            }
            "importfile" => {
                let (folder, file) = arg.split_once('=').context("Write folder=file.")?;
                self.import_deck_file(folder, Path::new(file), window, cx);
                Ok(())
            }
            "findmissing" => {
                self.find_missing_cards(window, cx);
                Ok(())
            }
            "addmagic" => {
                self.add_magic_set(window, cx);
                Ok(())
            }
            "magicadd" => {
                let dialog = self.magic_dialog().context("No dialog.")?;
                dialog.update(cx, |dialog, cx| dialog.add(cx));
                Ok(())
            }
            "findimport" => {
                let import = self.import_dialog().context("No dialog.")?;
                import.update(cx, |import, cx| import.find_all(cx));
                Ok(())
            }
            "magicpart" => {
                let dialog = self.magic_dialog().context("No dialog.")?;
                dialog.update(cx, |dialog, cx| {
                    dialog.show_part(crate::magic_set::dialog::Part::Magic, window, cx);
                });
                Ok(())
            }
            "magicpick" => {
                let dialog = self.magic_dialog().context("No dialog.")?;
                dialog.update(cx, |dialog, cx| dialog.toggle(arg, window, cx));
                Ok(())
            }
            "magicstop" => {
                crate::magic_set::jobs::jobs(cx).update(cx, |jobs, cx| jobs.stop(arg, cx));
                Ok(())
            }
            "magiccreate" => {
                let dialog = self.magic_dialog().context("No dialog.")?;
                dialog.update(cx, |dialog, cx| dialog.finish(cx));
                Ok(())
            }
            "formatsets" => {
                self.ask_format_sets(arg, window, cx);
                Ok(())
            }
            "magicclose" => {
                self.close_magic_sets(window, cx);
                Ok(())
            }
            "importcreate" => {
                let dialog = self.import_dialog().context("No dialog.")?;
                dialog.update(cx, |dialog, cx| dialog.create(cx));
                Ok(())
            }
            "dialog" => {
                self.show_set_picker(None, codes(), window, cx);
                Ok(())
            }
            "deck" => {
                let (folder, deck) = arg.rsplit_once('/').context("Write folder/name.")?;
                self.new_deck(folder, deck, window, cx).map(drop)
            }
            "open" => {
                self.open_deck(arg, window, cx);
                Ok(())
            }
            "overview" => {
                self.open_format_cards(arg, window, cx);
                Ok(())
            }
            "decks" => {
                self.open_decks_overview(arg, window, cx);
                Ok(())
            }
            "collectionpage" => {
                self.open_collection_file(arg, window, cx);
                Ok(())
            }
            "formatpage" => {
                self.open_format_file(arg, window, cx);
                Ok(())
            }
            "naming" => {
                self.ask_new_deck(arg.to_owned(), window, cx);
                Ok(())
            }
            "split" => {
                let direction = match arg {
                    "left" => SplitDirection::Left,
                    "up" => SplitDirection::Up,
                    "down" => SplitDirection::Down,
                    _ => SplitDirection::Right,
                };
                self.split(direction, window, cx);
                Ok(())
            }
            "pane" => {
                let pane = self.panes.get(arg.parse::<usize>()?).context("No such pane.")?.id;
                self.focus_pane(pane, cx);
                Ok(())
            }
            "toml" => self.set_active_view(CardView::Toml, window, cx),
            "preview" => self.set_active_view(CardView::Preview, window, cx),
            "history" => self.set_active_view(CardView::History, window, cx),
            "review" => self.set_active_view(CardView::Review, window, cx),
            "search" => {
                let words = arg.replace('_', " ");
                self.filter.update(cx, |input, cx| input.set_value(words, window, cx));
                self.search_changed(cx);
                Ok(())
            }
            "menu" => {
                let menu = crate::commands::MenuBar::ALL.into_iter().find(|menu| menu.title() == arg);
                self.open_bar_menu(menu_bar::Open::Menu(menu.context("No such menu.")?), window, cx);
                Ok(())
            }
            // The GitHub dialog on the active tab's collection.
            "github" => {
                use crate::github::dialog::Mode;
                let mode = match arg {
                    "invite" => Mode::Invite,
                    "stop" => Mode::StopSharing,
                    _ => Mode::Share,
                };
                let root = self.sync_root(cx).context("No collection's tab is active.")?;
                self.github_dialog_on(mode, Some(&root), window, cx);
                Ok(())
            }
            "ask" => {
                let message = arg.replace('_', " ");
                self.right_open = true;
                // AI prompt: constructed-request
                self.agent.update(cx, |agent, cx| agent.ask(&message, window, cx));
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
                self.add_to_deck(deck, &[(part, card::decks::Slot::Card(card.to_owned()))], cx)
            }
            other => bail!("No Constructed step {other}."),
        }
    }
}
