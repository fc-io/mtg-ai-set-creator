//! Flagging cards for later review (`card::flags`, `docs/features.md`):
//! Flag for Review… asks for an optional note in the palette's prompt,
//! writes `flag = true` and the note as the first comment of the card's
//! review thread (`card::reviews`); on a card already flagged it opens the
//! Review view to reply instead. Clear Flag removes the flag. Both are in
//! the Card menu, the palette (`⌘⇧L`), the card sidebar and the file
//! tree's menu.
//! Show Flagged Cards opens Cards with the card filter's Flagged
//! on; Review Flagged Cards asks the agent to look at every flagged card's
//! thread and propose fixes. A card open in a tab is changed through it (its
//! edits aren't lost), any other on disk.

use crate::palette::Palette;

use super::palette::PaletteKind;
use super::*;

actions!(workspace, [FlagForReview, ClearFlag, ShowFlaggedCards, ReviewFlaggedCards]);

/// Who the agent's flag notes are by in a thread (no login).
pub const AGENT_AUTHOR: &str = "Agent";

/// The flagged cards, as the agent's review request lists them.
pub(super) fn flagged_cards(root: &Path) -> Vec<(PathBuf, Card)> {
    crate::set_cards::SetCards::read_cards(root).into_iter().filter(|(_, card)| card.is_flagged()).collect()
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

    /// Asks for a note on `paths` (the first comment of each card's
    /// thread), then flags them. One card already flagged: its Review view,
    /// to reply there.
    pub(super) fn flag_for_review(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(first) = paths.first() else { return };
        let Some(card) = self.card_now(first, cx) else {
            self.notice = Some("Fix the card's TOML before flagging it".into());
            cx.notify();
            return;
        };
        if paths.len() == 1 && card.is_flagged() {
            self.open_review(first.clone(), window, cx);
            return;
        }
        let what = match paths.len() {
            1 => card.name.clone(),
            n => format!("{n} cards"),
        };
        let view = cx.new(|cx| {
            Palette::prompt(
                format!("Flag {what} for review: what to look at? (optional)"),
                "",
                "The first comment of its review thread, such as “Too strong at 3 mana?”; leave it blank for a flag without one.",
                window,
                cx,
            )
        });
        self.show_palette(view, PaletteKind::FlagNote(paths), window, cx);
    }

    /// Flags the cards at `paths` (`Some`), writing `note` as a comment
    /// on each when it isn't blank, or clears their flags (`None`),
    /// changing only the `flag` line.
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
                    let Some(text) = tab.read(cx).file_text(cx) else {
                        let why = tab.read(cx).unreadable().unwrap_or_default();
                        self.notice = Some(format!("Couldn't change the flag: {} {why}", path.display()).into());
                        cx.notify();
                        return;
                    };
                    let new = match note {
                        Some(_) => card::flags::set_text(&text),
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
                    Some(_) => card::flags::set(path),
                    None => card::flags::clear(path),
                },
            };
            let result = result.and_then(|()| match note.map(str::trim).filter(|note| !note.is_empty()) {
                Some(note) => self.comment_on(path, note, cx),
                None => Ok(()),
            });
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
        if note.is_some_and(|note| !note.trim().is_empty()) {
            self.reviews_changed(cx);
            let message = match paths {
                [path] => format!("Flag {} for review", card::paths::rel(&self.root(cx), path)),
                many => format!("Flag {} cards for review", many.len()),
            };
            self.commit_history(Some(message), cx);
        }
        cx.notify();
    }

    /// Writes `note` as a comment on the card at `path` by whoever is
    /// signed in (`reviews::author`).
    fn comment_on(&self, path: &Path, note: &str, cx: &App) -> anyhow::Result<()> {
        let root = self.root(cx);
        let author = super::reviews::author(&root, cx);
        card::reviews::write(&root, path, &author, note, card::archive::now(), card::reviews::Kind::Comment).map(drop)
    }

    /// The agent's card `text` for the card at `path` with a note in its
    /// flag (its `"flag": "note"`): the note posted to the card's thread as
    /// the agent's comment (`card::flag_notes::move_note`) and the text
    /// flagged `true`.
    pub(super) fn agent_flag_note(&mut self, root: &Path, path: &Path, text: String, cx: &mut Context<Self>) -> String {
        if card::flag_notes::legacy_note(&text).is_none() {
            return text;
        }
        let agent = card::reviews::Author { login: None, name: Some(AGENT_AUTHOR.into()) };
        match card::flag_notes::move_note(root, path, &text, &agent, card::archive::now()) {
            Ok(new) => {
                self.reviews_changed(cx);
                new
            }
            Err(err) => {
                eprintln!("mtg-ai-set-creator: the agent's flag note: {err:#}");
                text
            }
        }
    }

    /// [`Self::agent_flag_note`] for a card file the agent created.
    pub(super) fn agent_flag_note_on_disk(&mut self, root: &Path, path: &Path, cx: &mut Context<Self>) {
        let Ok(text) = std::fs::read_to_string(path) else { return };
        let new = self.agent_flag_note(root, path, text.clone(), cx);
        if new != text
            && let Err(err) = card::project::atomic_write(path, &new)
        {
            eprintln!("mtg-ai-set-creator: the agent's flag note: {err:#}");
        }
    }

    /// Opens Cards showing only the flagged cards.
    pub(super) fn show_flagged_cards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_cards(crate::set_overview::CardsFocus::Flagged, window, cx);
    }

    /// Asks the agent to look at every flagged card's thread and propose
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
        let prompt = crate::agent::prompt::review_flagged_request(&self.root(cx), &flagged);
        let shown = match flagged.len() {
            1 => format!("Review the flagged card, {}", flagged[0].1.name),
            n => format!("Review the {n} flagged cards"),
        };
        self.right_open = true;
        self.agent.update(cx, |agent, cx| agent.ask_shown(&prompt, shown, window, cx));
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
