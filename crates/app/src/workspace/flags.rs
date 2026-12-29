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
//!
//! A constructed deck is flagged by the same commands, its flag in its own
//! file and its thread in its collection's folder (`card::play`): Show Flagged
//! Decks searches the tree for `flag:`, Review Flagged Decks asks
//! Constructed's agent.

use anyhow::Context as _;

use crate::palette::Palette;

use super::palette::PaletteKind;
use super::*;

actions!(workspace, [FlagForReview, ClearFlag, ShowFlaggedCards, ReviewFlaggedCards]);

/// Who the agent's flag notes are by in a thread (no login).
pub use card::reviews::AGENT_AUTHOR;

/// A card or deck, for its flag.
struct Flaggable {
    name: String,
    flagged: bool,
}

/// The flagged cards, as the agent's review request lists them.
pub(super) fn flagged_cards(root: &Path) -> Vec<(PathBuf, Card)> {
    crate::set_cards::SetCards::read_cards(root).into_iter().filter(|(_, card)| card.is_flagged()).collect()
}

impl Workspace {
    /// The card or deck a command without a path is about: the active tab's.
    fn active_card_path(&mut self, cx: &mut Context<Self>) -> Option<PathBuf> {
        let path = self.active_card_tab().filter(|tab| tab.read(cx).has_review()).map(|tab| tab.read(cx).path().into());
        if path.is_none() {
            self.notice = Some(if self.is_constructed() { "Open a deck first" } else { "Open a card first" }.into());
            cx.notify();
        }
        path
    }

    /// The card or deck at `path` as it is now: its tab's text, else the
    /// file's.
    fn flaggable(&self, path: &Path, cx: &App) -> Option<Flaggable> {
        let text = self.current_text(path, cx)?;
        match self.deck_key_of(path) {
            Some(key) => {
                let deck = card::decks::DeckFile::parse(&text).ok()?;
                let name = if deck.name.trim().is_empty() { self.deck_name(&key) } else { deck.name.clone() };
                Some(Flaggable { name, flagged: deck.is_flagged() })
            }
            None => {
                let card = Card::from_toml(&text).ok()?;
                Some(Flaggable { flagged: card.is_flagged(), name: card.name })
            }
        }
    }

    /// Asks for a note on `paths` (the first comment of each card's
    /// thread), then flags them. One card already flagged: its Review view,
    /// to reply there.
    pub(super) fn flag_for_review(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(first) = paths.first() else { return };
        let is_deck = self.deck_key_of(first).is_some();
        let Some(card) = self.flaggable(first, cx) else {
            let what = if is_deck { "deck" } else { "card" };
            self.notice = Some(format!("Fix the {what}'s TOML before flagging it").into());
            cx.notify();
            return;
        };
        if paths.len() == 1 && card.flagged {
            self.open_review(first.clone(), window, cx);
            return;
        }
        let what = match paths.len() {
            1 => card.name.clone(),
            n => format!("{n} cards"),
        };
        let hint = match is_deck {
            false => {
                "The first comment of its review thread, such as “Too strong at 3 mana?”; leave it blank for a flag \
                 without one."
            }
            true => {
                "The first comment of its review thread, such as “Too few lands?”; leave it blank for a flag without \
                 one."
            }
        };
        let view = cx.new(|cx| {
            Palette::prompt(format!("Flag {what} for review: what to look at? (optional)"), "", hint, window, cx)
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
        if !self.change_flags(paths, note, window, cx) {
            return;
        }
        let noted = note.is_some_and(|note| !note.trim().is_empty());
        if noted {
            self.reviews_changed(cx);
        }
        // A deck's file isn't its tab's to write, so its change is recorded
        // here, note or not.
        if noted || self.is_constructed() {
            let message = match (paths, note) {
                ([path], Some(_)) => format!("Flag {} for review", self.review_subject(path, cx)),
                ([path], None) => format!("Clear the flag of {}", self.review_subject(path, cx)),
                (many, _) => format!("Flag {} cards for review", many.len()),
            };
            self.commit_history(Some(message), cx);
        }
    }

    /// [`Self::set_flags`] without recording it in the history; whether
    /// every flag was changed (the status bar says why not).
    pub(super) fn change_flags(
        &mut self,
        paths: &[PathBuf],
        note: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut changed = Vec::new();
        for path in paths {
            if let Some(key) = self.deck_key_of(path) {
                match self.flag_deck(&key, note, cx) {
                    Ok(name) => changed.push(name),
                    Err(err) => {
                        self.notice = Some(format!("Couldn't change the flag: {err:#}").into());
                        cx.notify();
                        return false;
                    }
                }
                continue;
            }
            let result = match self.card_tab_for(path, cx) {
                Some(tab) => {
                    let Some(text) = tab.read(cx).file_text(cx) else {
                        let why = tab.read(cx).unreadable().unwrap_or_default();
                        self.notice = Some(format!("Couldn't change the flag: {} {why}", path.display()).into());
                        cx.notify();
                        return false;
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
                Ok(()) => changed.push(self.flaggable(path, cx).map(|card| card.name).unwrap_or_default()),
                Err(err) => {
                    self.notice = Some(format!("Couldn't change the flag: {err:#}").into());
                    cx.notify();
                    return false;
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
        true
    }

    /// Flags the deck `key` with `note`, or clears its flag; its name. Its
    /// waiting edits are saved first ([`Self::settle_deck`]), then only the
    /// flag's line of its file changes, and its preview takes that in.
    fn flag_deck(&mut self, key: &str, note: Option<&str>, cx: &mut Context<Self>) -> anyhow::Result<String> {
        let key = self.settle_deck(key, cx)?;
        let library = self.library().cloned().context("There is no Play library.")?;
        library.flag_deck(&key, note.is_some())?;
        if let Some(view) = self.open_deck_view(&key) {
            view.update(cx, |view, cx| view.reread(cx));
        }
        if let Some(note) = note.map(str::trim).filter(|note| !note.is_empty())
            && let Some(path) = self.deck_file(&key)
        {
            self.comment_on(&path, note, cx)?;
        }
        self.library_edited(cx);
        Ok(self.deck_name(&key))
    }

    /// Writes `note` as a comment on the card at `path` by whoever is
    /// signed in (`reviews::author`).
    fn comment_on(&self, path: &Path, note: &str, cx: &App) -> anyhow::Result<()> {
        let root = self.root(cx);
        let author = super::reviews::author(&super::reviews::home(&root, path), cx);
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

    /// Opens Cards showing only the flagged cards; in Constructed the
    /// tree, searched for the flagged decks.
    pub(super) fn show_flagged_cards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.kind() {
            WorkspaceKind::Set => self.open_cards(crate::set_overview::CardsFocus::Flagged, window, cx),
            WorkspaceKind::Constructed => {
                self.left_open = true;
                self.filter.update(cx, |input, cx| input.set_value("flag:", window, cx));
                self.search_changed(cx);
                cx.notify();
            }
            WorkspaceKind::Limited => {}
        }
    }

    /// Asks the agent to look at every flagged card's thread and propose
    /// fixes, which come back as its usual reviewable changes.
    pub(super) fn review_flagged_cards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        if let Some(library) = self.library().cloned() {
            return self.review_flagged_decks(&library, window, cx);
        }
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

    /// [`Self::review_flagged_cards`] for the library's decks.
    fn review_flagged_decks(&mut self, library: &card::play::Library, window: &mut Window, cx: &mut Context<Self>) {
        let flagged = crate::agent::play::flagged::decks(library);
        if flagged.is_empty() {
            self.notice = Some("No deck is flagged for review".into());
            cx.notify();
            return;
        }
        // AI prompt: review-flagged-decks
        let prompt = crate::agent::play::flagged::request(library, &flagged);
        let shown = match flagged.as_slice() {
            [(_, deck)] => format!("Review the flagged deck, {}", deck.name),
            many => format!("Review the {} flagged decks", many.len()),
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
