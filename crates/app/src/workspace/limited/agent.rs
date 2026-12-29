//! The agent in Limited: what a request is told of the active tab
//! ([`LimitedContext`]), and making, undoing and redoing what an answer does
//! to your deck ([`Workspace::apply_agent_batch`],
//! [`Workspace::undo_agent_reply`] and [`Workspace::redo_agent_reply`] come
//! here). The change is a step of the deck's own undo
//! ([`crate::draft_view::edit_event_deck`]), so ⌘Z in the tab takes it back
//! too; the event's file is written as any change of yours to it is.

use anyhow::{Context as _, Result};
use card::draft::layout::Arranged;

use super::*;
use crate::agent::limited::LimitedContext;
use crate::agent::limited::steps::{self, DeckEdit};
use crate::agent::{AgentAction, AgentContext, Applied, Back, Redone};
use crate::draft_view::{DraftView, edit_event_deck, turn_event_deck};

impl Workspace {
    /// The agent's context: the active tab's set, and its event as you may
    /// know it; the set's drafts aren't read yet ([`LimitedContext::load`]).
    pub(in crate::workspace) fn limited_context(&self, cx: &App) -> AgentContext {
        let set = self.active_limited_set(cx).filter(|set| !set.missing);
        let page = match self.active_item() {
            Some(TabItem::Limited(page)) => Some(page.read(cx)),
            _ => None,
        };
        let view = page.and_then(LimitedPage::view).map(|view| view.read(cx));
        let limited = LimitedContext {
            root: set.map(|set| set.root.clone()).unwrap_or_default(),
            set: set.map(|set| format!("{} ({})", set.name, set.code)).unwrap_or_default(),
            tab: page.map_or_else(|| "none of an event or the set".into(), |page| page.title().to_string()),
            event: view.and_then(DraftView::event_for_agent),
            lobby: view.and_then(DraftView::lobby_for_agent),
            history: Default::default(),
        };
        AgentContext { root: self.root(cx), limited: Some(Box::new(limited)), ..Default::default() }
    }

    /// Makes an answer's changes to decks, each event's as one step.
    pub(in crate::workspace) fn apply_limited_batch(
        &mut self,
        actions: Vec<AgentAction>,
        cx: &mut Context<Self>,
    ) -> Result<Vec<Applied>> {
        let mut applied = Vec::new();
        for action in actions {
            let AgentAction::Limited(edit) = action else { continue };
            match self.change_event_deck(&edit, cx) {
                Ok(chip) => applied.push(chip),
                Err(err) if applied.is_empty() => return Err(err.context("nothing of it was changed")),
                Err(error) => return Err(anyhow::Error::new(crate::agent::Stopped { applied, error })),
            }
        }
        Ok(applied)
    }

    fn change_event_deck(&mut self, edit: &DeckEdit, cx: &mut Context<Self>) -> Result<Applied> {
        let (root, id) = self.event_at(&edit.file)?;
        let pages = self.limited_pages();
        let page = pages.iter().map(|page| page.read(cx)).find(|page| page.path() == edit.file);
        let drawn = page.and_then(LimitedPage::view).and_then(|view| view.read(cx).deck_drawn());
        let mut changes = Vec::new();
        let (before, after) = edit_event_deck(&root, &id, cx, |d| {
            let was = d.clone();
            edit.steps.iter().try_for_each(|step| step.make(d, drawn))?;
            changes = steps::changes(&was, d);
            Ok(())
        })?;
        self.event_written(&root, &format!("drafts/{id}.json"), cx);
        let mut chip = Applied::new("Changed", edit.file.clone());
        chip.changes = changes.into_iter().map(|change| change.field).collect();
        // The deck alone: the file has the whole table.
        chip.before = Some(serde_json::to_string(&before)?);
        chip.after = Some(serde_json::to_string(&after)?);
        Ok(chip)
    }

    /// Puts the deck `chip` changed back as it was, or (`redo`) as the
    /// answer made it.
    fn turn_chip(&mut self, chip: &Applied, redo: bool, cx: &mut Context<Self>) -> Result<()> {
        let (root, id) = self.event_at(&chip.path)?;
        let deck = |text: &Option<String>| -> Result<Arranged> {
            Ok(serde_json::from_str(text.as_deref().context("it isn't known how the deck was")?)?)
        };
        let (before, after) = (deck(&chip.before)?, deck(&chip.after)?);
        let turn = if redo { (&before, &after) } else { (&after, &before) };
        turn_event_deck(&root, &id, turn, redo, cx)?;
        self.event_written(&root, &format!("drafts/{id}.json"), cx);
        Ok(())
    }

    /// Undoes an answer's changes to decks, last first; how many. The status
    /// bar says what it left.
    pub(in crate::workspace) fn undo_limited_reply(
        &mut self,
        applied: &mut [Applied],
        cx: &mut Context<Self>,
    ) -> usize {
        let mut undone = 0;
        for chip in applied.iter_mut().rev().filter(|chip| chip.back.is_none() && chip.before.is_some()) {
            match self.turn_chip(chip, false, cx) {
                Ok(()) => {
                    chip.back = chip.after.clone().map(Back::Text);
                    undone += 1;
                }
                Err(err) => {
                    let undo = crate::keys::label("secondary-z");
                    self.notice = Some(
                        format!("Can't undo that answer: {err:#}. {undo} in the deck goes back a step at a time.")
                            .into(),
                    );
                }
            }
        }
        cx.notify();
        undone
    }

    /// Makes what [`Self::undo_limited_reply`] undid again, where the deck
    /// still is as the Undo left it.
    pub(in crate::workspace) fn redo_limited_reply(
        &mut self,
        applied: &mut [Applied],
        cx: &mut Context<Self>,
    ) -> Redone {
        let mut redone = Redone::default();
        for chip in applied.iter_mut().filter(|chip| chip.back.is_some()) {
            match self.turn_chip(chip, true, cx) {
                Ok(()) => {
                    chip.back = None;
                    redone.done += 1;
                }
                Err(err) => redone.left.push(format!("the deck ({err:#})")),
            }
        }
        cx.notify();
        redone
    }
}
