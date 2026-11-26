//! Flagging cards for later review (`card::flags`, `docs/features.md`):
//! Flag for Review… asks for an optional note in the palette's prompt and
//! writes the card's `flag` line, Clear Flag removes it, from the Card
//! menu, the palette (`⌘⇧L`), the card sidebar and the file tree's menu.
//! Show Flagged Cards opens the overview with the card filter's Flagged
//! on; Review Flagged Cards asks the agent to look at every flagged card's
//! note and propose fixes. A card open in a tab is changed through it (its
//! edits aren't lost), any other on disk.

use crate::palette::Palette;

use super::palette::PaletteKind;
use super::*;

actions!(workspace, [FlagForReview, ClearFlag, ShowFlaggedCards, ReviewFlaggedCards]);

/// The flagged cards, as the agent's review request lists them.
pub(super) fn flagged_cards(root: &Path) -> Vec<(PathBuf, Card)> {
    crate::set_overview::SetOverview::read_cards(root).into_iter().filter(|(_, card)| card.is_flagged()).collect()
}

impl Workspace {
    /// The card a command without a path is about: the active card tab's.
    fn active_card_path(&mut self, cx: &mut Context<Self>) -> Option<PathBuf> {
        let path = self.active_card_tab().filter(|tab| tab.read(cx).is_card()).map(|tab| tab.read(cx).path().into());
        if path.is_none() {
            self.notice = Some("Open a card first".into());
            cx.notify();
        }
        path
    }

    /// The card at `path` as it is now: its tab's text, else the file's.
    fn card_now(&self, path: &Path, cx: &App) -> Option<Card> {
        Card::from_toml(&self.current_text(path, cx)?).ok()
    }

    /// Asks for the note of the flag on `paths` (starting with the first
    /// card's note, to edit it), then flags them.
    pub(super) fn flag_for_review(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(first) = paths.first() else { return };
        let Some(card) = self.card_now(first, cx) else {
            self.notice = Some("Fix the card's TOML before flagging it".into());
            cx.notify();
            return;
        };
        let note = card.flag_note().unwrap_or_default().to_string();
        let what = match paths.len() {
            1 => card.name.clone(),
            n => format!("{n} cards"),
        };
        let view = cx.new(|cx| {
            Palette::prompt(
                format!("Flag {what} for review: what to look at? (optional)"),
                &note,
                "A short note, such as “Too strong at 3 mana?”; leave it blank for a flag without one.",
                window,
                cx,
            )
        });
        self.show_palette(view, PaletteKind::FlagNote(paths), window, cx);
    }

    /// Flags the cards at `paths` with `note` (`Some("")`: no note) or
    /// clears their flags (`None`), changing only the `flag` line.
    pub(super) fn set_flags(
        &mut self,
        paths: &[PathBuf],
        note: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut changed = Vec::new();
        for path in paths {
            let result = match self.card_tab_for(path, cx) {
                Some(tab) => {
                    let text = tab.read(cx).text(cx);
                    let new = match note {
                        Some(note) => card::flags::set_text(&text, note),
                        None => card::flags::clear_text(&text),
                    };
                    new.map(|new| {
                        if new != text {
                            tab.update(cx, |tab, cx| {
                                tab.set_text(&new, window, cx);
                                tab.write_now(cx);
                            });
                        }
                    })
                }
                None => match note {
                    Some(note) => card::flags::set(path, note),
                    None => card::flags::clear(path),
                },
            };
            match result {
                Ok(()) => changed.push(self.card_now(path, cx).map(|card| card.name).unwrap_or_default()),
                Err(err) => {
                    self.notice = Some(format!("Couldn't change the flag: {err:#}").into());
                    cx.notify();
                    return;
                }
            }
        }
        let names = match changed.as_slice() {
            [one] => one.clone(),
            many => format!("{} cards", many.len()),
        };
        self.notice = Some(match note {
            Some(_) => format!("Flagged {names} for review").into(),
            None => format!("Cleared the flag of {names}").into(),
        });
        // The tree's and overview's markers follow at once.
        self.refresh_entries_from(cx);
        self.sync_filter_facts(cx);
        cx.notify();
    }

    /// Opens the overview showing only the flagged cards.
    pub(super) fn show_flagged_cards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filters.update(cx, |state, cx| state.change(|filter| filter.flagged = true, cx));
        self.open_overview(window, cx);
    }

    /// Asks the agent to look at every flagged card's note and propose
    /// fixes, which come back as its usual reviewable changes.
    pub(super) fn review_flagged_cards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        let flagged = flagged_cards(&self.root(cx));
        if flagged.is_empty() {
            self.notice = Some("No card is flagged for review".into());
            cx.notify();
            return;
        }
        // AI prompt: review-flagged
        let prompt = crate::agent::prompt::review_flagged_request(&flagged);
        let shown = match flagged.len() {
            1 => format!("Review the flagged card, {}", flagged[0].1.name),
            n => format!("Review the {n} flagged cards"),
        };
        self.right_open = true;
        self.agent.update(cx, |agent, cx| agent.ask_for_review(&prompt, shown, window, cx));
        cx.notify();
    }

    pub(super) fn flag_actions(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_action(cx.listener(|this, _: &FlagForReview, window, cx| {
            if let Some(path) = this.active_card_path(cx) {
                this.flag_for_review(vec![path], window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &ClearFlag, window, cx| {
            if let Some(path) = this.active_card_path(cx) {
                this.set_flags(&[path], None, window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &ShowFlaggedCards, window, cx| this.show_flagged_cards(window, cx)))
        .on_action(cx.listener(|this, _: &ReviewFlaggedCards, window, cx| this.review_flagged_cards(window, cx)))
    }
}
