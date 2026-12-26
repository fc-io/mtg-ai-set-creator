//! Play Mode's Home page, in three areas: **Limited** (the set to draft
//! in, a new event, the set's draft history), **Games** (the set's and the
//! library's games) and **Constructed** (the sets in the constructed pool
//! and the library's decks). And the Constructed Decks page, where the
//! deck builder mounts ([`DraftView::mount_deck_builder`]).
use super::pages::{button, heading, note, panel, row, stack, stamp};
use super::sets::{DeckWanted, Games};
use super::*;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use std::cell::RefCell;
use std::rc::Rc;

/// The constructed deck builder's tab: "Constructed Decks", so it doesn't
/// read like the open draft's Deck builder beside it.
pub(crate) const DECKS_TAB: &str = "Constructed Decks";

/// Where a list's rows were at the last frame, and the window's height:
/// only rows near the screen draw their card ([`DraftView::signature`]),
/// so a long history renders and decodes no more than the screen shows.
#[derive(Clone, Default)]
pub(super) struct Seen(Rc<RefCell<(Vec<Bounds<Pixels>>, Pixels)>>);

impl Seen {
    /// Whether row `ix` is within a screen of the window: before the first
    /// frame, the first few rows.
    pub(super) fn near(&self, ix: usize) -> bool {
        let seen = self.0.borrow();
        match seen.0.get(ix) {
            Some(bounds) => near(bounds, seen.1),
            None => ix < 6,
        }
    }

    /// Follows `list`'s rows: a row coming near the screen, or leaving it,
    /// draws `view` again.
    fn track(&self, list: Div, drawn: Vec<bool>, view: EntityId) -> Div {
        let seen = self.clone();
        list.on_children_prepainted(move |rows, window, cx| {
            let height = window.viewport_size().height;
            let now: Vec<bool> = rows.iter().map(|bounds| near(bounds, height)).collect();
            *seen.0.borrow_mut() = (rows, height);
            if now != drawn {
                cx.notify(view);
            }
        })
    }
}

pub(super) fn near(bounds: &Bounds<Pixels>, height: Pixels) -> bool {
    bounds.bottom() >= -height && bounds.top() <= height * 2.
}

/// A choice that can't be made now: drawn as a button, does nothing.
fn unavailable(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    ui::small_button(id, label, cx).py_1().px_3().cursor_default().text_color(theme::colors(cx).text_placeholder)
}

/// Whether a game was closed without a result ([`card::game::Game::close`]):
/// it waits under Closed, as closed drafts do.
fn game_closed(game: &card::game::Game) -> bool {
    game.closed
}

/// "Ann vs Bo · Mar 3, 2027 14:05", for a game in a list: the players
/// as the table shows them (`me`, the person's first name, for an old
/// save's "You"; [`crate::game_view::shown_names`]).
pub(super) fn game_line(game: &card::game::Game, me: Option<&str>) -> String {
    format!("{}   ·   {}", crate::game_view::shown_names(game, me), stamp(&game.id))
}

/// Home's Delete for the library game `id`: it never clears the notice by
/// itself ([`DraftView::delete_library_game`]), so a click that deletes
/// nothing keeps its Undo.
fn delete_button(cx: &Context<DraftView>, button: impl Into<ElementId>, id: String) -> Stateful<Div> {
    ui::small_button(button, "Delete", cx).py_1().px_3().on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
        if let Err(err) = v.delete_library_game(&id, e.click_count(), cx) {
            v.error = Some(format!("{err:#}"));
        }
        cx.notify();
    }))
}

impl DraftView {
    /// A history row's card: the most costly one you drafted
    /// ([`Draft::signature_card`]), as dealt; an empty outline before your
    /// first pick, or while the row is far from the screen.
    fn signature(&self, d: &Draft, ix: usize, shown: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // Points that zoom with the window, as `pt` lengths do.
        let width = px(64. * crate::zoom::get(cx));
        let Some(id) = d.signature_card().filter(|_| shown) else {
            let height = crate::card_image::height_for(width);
            let c = theme::colors(cx);
            return div()
                .flex_none()
                .w(width)
                .h(height)
                .rounded(crate::card_image::corner_radius(width))
                .border_1()
                .border_color(c.border)
                .into_any_element();
        };
        let name: SharedString = self.name(d, id).into();
        let image = crate::card_image::view(
            self.shown(d, id),
            self.card_set(d),
            self.card_root(d),
            width,
            format!("signature-{}", d.id),
            window,
            cx,
        );
        div()
            .id(("signature", ix))
            .flex_none()
            .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
            .child(image)
            .into_any_element()
    }

    pub(super) fn home_page(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut page = stack().gap_4().child(ui::page_heading(
            "Home",
            "Draft and play your sets: limited in one set, constructed across several",
            cx,
        ));
        for problem in self.play.error.iter().chain(&self.play.problems) {
            page = page.child(note(problem.clone(), cx));
        }
        page.child(self.limited_area(window, cx)).child(self.games_area(cx)).child(self.constructed_area(cx))
    }

    fn limited_area(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut area = panel(cx).gap_3().child(row().child(heading("Limited")).child(note(
            "Booster draft, Sealed and Arena in one set. Drafts and their games are saved in the set’s drafts/ and games/.",
            cx,
        )));
        let mut picker = row().child(div().w(pt(56.)).child("Set"));
        let known = self.play.picker();
        for (i, set) in known.iter().enumerate() {
            let active = self.limited().is_some_and(|root| card::platform::canonical_or_same(&set.path) == root);
            if set.is_missing() {
                picker = picker.child(unavailable(("limited-set", i), format!("{} (missing)", set.label()), cx));
                continue;
            }
            let path = set.path.clone();
            picker = picker.child(button(cx, ("limited-set", i), set.label(), active, move |v, cx| {
                v.use_set(Some(path.clone()), cx);
                Ok(())
            }));
        }
        if known.is_empty() {
            match self.limited() {
                // A set Play Mode has no library to remember.
                Some(_) => {
                    picker =
                        picker.child(button(cx, ("limited-set", 0usize), self.set.name.clone(), true, |_, _| Ok(())))
                }
                None => {
                    picker = picker
                        .child(note("Open a set in an editor window (File ▸ Open Recent) and it shows up here.", cx))
                }
            }
        }
        area = area.child(picker);
        if self.limited().is_none() {
            return area.child(note("Pick a set to draft in.", cx));
        }
        area.child(div().child(heading("New event"))).child(self.formats(cx)).child(self.draft_history(window, cx))
    }

    fn draft_history(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut list = stack().child(heading("Draft history"));
        if self.history.is_empty() {
            list = list.child(note("Choose a format above. Your saved events will appear here.", cx));
        }
        let drawn: Vec<bool> = (0..self.history.len()).map(|ix| self.history_rows.near(ix)).collect();
        let mut rows = stack();
        for (i, d) in self.history.iter().enumerate() {
            let n = d.pool(0).len();
            let title = if d.revealed {
                "Review"
            } else if d.complete() {
                "Build deck"
            } else {
                "Resume"
            };
            // Each button keeps its draft's id, not its row: the list may
            // change (a sync, the watcher) before the click.
            let id = d.id.clone();
            let mut actions = row().child(
                button(cx, ("load", i), title, true, move |v, cx| {
                    let d = store::read(&v.root, &id).map_err(|_| anyhow::anyhow!("That draft is gone."))?;
                    v.activate(d, true);
                    v.drive(cx);
                    Ok(())
                })
                .test_support(),
            );
            if d.unfinished() {
                let id = d.id.clone();
                actions = actions.child(button(cx, ("close", i), "Close", false, move |v, cx| v.close_draft(&id, cx)));
            }
            if d.complete() {
                let (same, exclude) = (d.id.clone(), d.id.clone());
                actions = actions
                    .child(button(
                        cx,
                        ("redraft", i),
                        if d.deal.format == Format::Arena { "Same offers" } else { "Same packs" },
                        false,
                        move |v, _| {
                            let deal = v.history.iter().find(|d| d.id == same).map(|d| d.deal.clone());
                            let deal = deal.ok_or_else(|| anyhow::anyhow!("That draft is gone."))?;
                            v.format = deal.format;
                            v.navigate(Page::Setup);
                            v.selected = None;
                            // An old Sealed or Arena event of eight seats
                            // replays with your seat's packs alone.
                            v.preview = Some(deal.only_your_seat());
                            v.error = None;
                            Ok(())
                        },
                    ))
                    .child(button(
                        cx,
                        ("exclude", i),
                        match (d.deal.format, d.excluded) {
                            (Format::Sealed, true) => "Include in analytics & Arena offers",
                            (Format::Sealed, false) => "Exclude from analytics & Arena offers",
                            (_, true) => "Include in rankings",
                            (_, false) => "Exclude from rankings",
                        },
                        false,
                        move |v, cx| {
                            let mut record = store::read(&v.root, &exclude)?;
                            record.excluded = !record.excluded;
                            store::save(&v.root, &record)?;
                            cx.emit(DraftEvent::Changed(format!("drafts/{}.json", record.id)));
                            v.refresh();
                            Ok(())
                        },
                    ));
            }
            let card = self.signature(d, i, drawn[i], window, cx);
            let details = stack()
                .flex_1()
                .child(
                    row()
                        .child(heading(format!("{}   ·   {}", d.deal.format.label(), d.deal.name)))
                        .child(note(stamp(&d.id), cx)),
                )
                .child(format!(
                    "{}   ·   {}   ·   {} builds   ·   Seed {}",
                    if d.deal.format == Format::Sealed {
                        format!("{n} cards in pool")
                    } else {
                        format!("{n} / {} picks", d.deal.picks_per_seat())
                    },
                    if d.local { setup::NON_LLM_BOTS } else { &d.model },
                    d.builds.len(),
                    d.deal.seed
                ))
                .child(actions);
            rows = rows.child(
                panel(cx)
                    .bg(theme::colors(cx).editor_background)
                    .flex_row()
                    .items_start()
                    .gap_3()
                    .child(card)
                    .child(details),
            );
        }
        list = list.child(self.history_rows.track(rows, drawn, cx.entity_id()));
        list = list.child(note("Saved in this set’s drafts/ folder. Shared sets also share the draft log.", cx));
        if !self.closed.is_empty() {
            list = list.child(self.closed_group(window, cx));
        }
        list
    }

    /// Closed drafts, folded away at the bottom, each with Reopen.
    fn closed_group(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let fold = if self.show_closed { "▾" } else { "▸" };
        let group = stack().child(row().child(button(
            cx,
            "show-closed",
            format!("{fold} Closed ({})", self.closed.len()),
            false,
            |v, _| {
                v.show_closed = !v.show_closed;
                Ok(())
            },
        )));
        if !self.show_closed {
            return group;
        }
        let drawn: Vec<bool> = (0..self.closed.len()).map(|ix| self.closed_rows.near(ix)).collect();
        let mut rows = stack();
        for (i, d) in self.closed.iter().enumerate() {
            let id = d.id.clone();
            let picks = match d.deal.format {
                Format::Sealed => format!("{} cards in pool", d.pool(0).len()),
                _ => format!("{} / {} picks", d.pool(0).len(), d.deal.picks_per_seat()),
            };
            let card = self.signature(d, 10_000 + i, drawn[i], window, cx);
            let reopen = button(cx, ("reopen", i), "Reopen", false, move |v, cx| v.reopen_draft(&id, cx));
            rows = rows.child(
                row().items_start().gap_3().child(card).child(
                    stack()
                        .child(format!("{}   ·   {}", d.deal.format.label(), d.deal.name))
                        .child(note(format!("{picks}   ·   {}", stamp(&d.id)), cx))
                        .child(row().child(reopen)),
                ),
            );
        }
        group.child(self.closed_rows.track(rows, drawn, cx.entity_id()))
    }

    /// Closes the unfinished draft `id`: its bots stop at once (a reply on
    /// its way is dropped, as going Home drops it), and it leaves the list,
    /// the rankings and the games' decks until it is reopened.
    pub(super) fn close_draft(&mut self, id: &str, cx: &mut Context<Self>) -> Result<()> {
        if self.current.as_ref().is_some_and(|d| d.id == id) {
            self.job = None;
            self.epoch += 1;
            self.busy = false;
            self.current = None;
            self.page = Page::History;
        }
        let mut record = store::read(&self.root, id)?;
        ensure!(record.unfinished(), "A finished draft stays: exclude it from the rankings instead.");
        record.closed = true;
        store::save(&self.root, &record)?;
        cx.emit(DraftEvent::Changed(format!("drafts/{id}.json")));
        self.refresh();
        Ok(())
    }

    /// Puts a closed draft back in the list as it was. An LLM draft resumes
    /// paused, as any LLM draft opened from Home does.
    pub(super) fn reopen_draft(&mut self, id: &str, cx: &mut Context<Self>) -> Result<()> {
        let mut record = store::read(&self.root, id)?;
        record.closed = false;
        store::save(&self.root, &record)?;
        cx.emit(DraftEvent::Changed(format!("drafts/{id}.json")));
        self.refresh();
        if self.closed.is_empty() {
            self.show_closed = false;
        }
        Ok(())
    }

    /// Why Home's New limited game and New constructed game can't start
    /// a game now, each `None` when it can: a limited game needs a set, a
    /// constructed one the Play library and a deck that reads.
    pub(super) fn new_game_blockers(&self) -> [Option<&'static str>; 2] {
        let limited = self.limited().is_none().then_some("Pick a set under Limited first.");
        let constructed = if self.constructed.is_none() {
            Some("Constructed needs the Play library.")
        } else if self.play.decks.iter().all(|deck| deck.error.is_some()) {
            Some("Build a deck first: New Deck under Constructed.")
        } else {
            None
        };
        [limited, constructed]
    }

    fn games_area(&self, cx: &Context<Self>) -> Div {
        let [limited, constructed] = self.new_game_blockers();
        let mut actions = row();
        actions = match limited {
            None => actions.child(button(cx, "new-limited-game", "New limited game →", true, |v, cx| {
                v.open_games(cx);
                Ok(())
            })),
            Some(why) => actions.child(unavailable("new-limited-game", "New limited game", cx)).child(note(why, cx)),
        };
        actions = match constructed {
            None => actions.child(button(cx, "new-constructed-game", "New constructed game →", false, |v, cx| {
                v.open_constructed_games(cx);
                Ok(())
            })),
            Some(why) => {
                actions.child(unavailable("new-constructed-game", "New constructed game", cx)).child(note(why, cx))
            }
        };
        let mut area =
            panel(cx).gap_3().child(row().child(heading("Games")).child(note(
                "A paper-style table: nothing is refused, everything is logged and can be taken back.",
                cx,
            )));
        area = area.child(actions);
        // Closed games go to a Closed group as closed drafts do; the Games
        // page reopens them.
        let (closed, open): (Vec<_>, Vec<_>) = self.play.games.iter().partition(|(_, game)| game_closed(game));
        let games = self.game.as_ref().or(self.constructed.as_ref());
        let me = games.and_then(|games| games.read(cx).me().map(str::to_owned));
        for (i, (kind, game)) in open.iter().take(6).enumerate() {
            let (kind, id) = (*kind, game.id.clone());
            let label = match kind {
                Games::Limited => format!("Limited   ·   {}", self.set.name),
                Games::Constructed => "Constructed".to_owned(),
            };
            let delete_id = id.clone();
            let resume = button(cx, ("resume-game", i), "Resume", false, move |v, cx| v.resume_game(kind, &id, cx));
            let line = row().child(resume).child(game_line(game, me.as_deref())).child(note(label, cx));
            // The library's games; a limited one goes from the editor's
            // file tree, into its set's Archive.
            area =
                area.child(line.when(kind == Games::Constructed, |line| {
                    line.child(delete_button(cx, ("delete-game", i), delete_id))
                }));
        }
        if open.is_empty() {
            area = area.child(note("Your games will appear here.", cx));
        }
        if !closed.is_empty() {
            area = area.child(note(format!("Closed ({}): reopen them on the Games page.", closed.len()), cx));
        }
        if !self.play.broken_games.is_empty() {
            let count = match self.play.broken_games.len() {
                1 => "One game file doesn’t read and isn’t listed:".to_owned(),
                n => format!("{n} game files don’t read and aren’t listed:"),
            };
            area = area.child(note(count, cx).text_color(theme::colors(cx).error));
            for (i, (kind, broken)) in self.play.broken_games.iter().enumerate() {
                let place = match kind {
                    Games::Limited => self.set.name.clone(),
                    Games::Constructed => "the Play library".to_owned(),
                };
                let line = note(format!("{} in {place}: {}", broken.file, broken.error), cx);
                let id = (*kind == Games::Constructed).then(|| crate::game_view::broken_id(&broken.file)).flatten();
                area = area.child(match id {
                    Some(id) => row().child(delete_button(cx, ("delete-broken-game", i), id)).child(line),
                    None => line,
                });
            }
        }
        area
    }

    fn constructed_area(&self, cx: &Context<Self>) -> Div {
        let mut area =
            panel(cx).gap_3().child(row().child(heading("Constructed")).child(note(
                "Decks of cards from several sets, kept in the Play library with a history of its own.",
                cx,
            )));
        if self.library().is_none() {
            return area.child(note("Constructed needs the Play library, which isn’t available.", cx));
        }
        let mut pool = row().child(div().w(pt(56.)).child("Sets"));
        for (i, set) in self.play.sets.list().iter().enumerate() {
            let label = format!("{} {}", if set.constructed { "✓" } else { "+" }, set.label());
            if set.is_missing() {
                pool = pool.child(unavailable(("pool-set", i), format!("{label} (missing)"), cx));
                continue;
            }
            let (code, on) = (set.code.clone(), !set.constructed);
            pool = pool.child(button(cx, ("pool-set", i), label, set.constructed, move |v, cx| {
                v.set_constructed(&code, on, cx);
                Ok(())
            }));
        }
        if self.play.sets.list().is_empty() {
            pool = pool.child(note("No sets yet: open one in an editor window.", cx));
        }
        area = area.child(pool).child(row().child(heading("Decks")).child(button(
            cx,
            "new-deck",
            "New Deck",
            true,
            |v, cx| {
                v.open_decks(Some(DeckWanted::New), cx);
                Ok(())
            },
        )));
        if self.play.decks.is_empty() {
            area = area.child(note("No decks yet.", cx));
        }
        for (i, deck) in self.play.decks.iter().enumerate() {
            let facts = deck_facts(deck);
            let stem = deck.stem.clone();
            area = area.child(
                row()
                    .child(button(cx, ("deck", i), deck.name.clone(), false, move |v, cx| {
                        v.open_decks(Some(DeckWanted::Open(stem.clone())), cx);
                        Ok(())
                    }))
                    .child(note(facts, cx)),
            );
        }
        area
    }

    /// Delete on Home's row of a library game (or a file of the library's
    /// that doesn't read): through the constructed table, which closes it
    /// first if it is open there. The notice offers Undo.
    pub(crate) fn delete_library_game(&mut self, id: &str, clicks: usize, cx: &mut Context<Self>) -> Result<()> {
        let games = self.constructed.clone().ok_or_else(|| anyhow::anyhow!("Constructed needs the Play library."))?;
        // The second click of a double-click, one within a moment of the
        // last Delete, or one on a game already gone (the list not read
        // again yet): nothing, the notice and its Undo as they are.
        let Some(mut deleted) = games.update(cx, |games, cx| games.delete_clicked(id, clicks, cx))? else {
            return Ok(());
        };
        deleted.notice = format!(
            "Deleted {}: Undo brings it back; later, Restore under Recently Deleted on the Games page does.",
            deleted.label
        );
        self.notice = deleted.notice.clone();
        self.undo_game = Some(deleted);
        self.reload_home(cx);
        Ok(())
    }

    /// Undo of Home's notice: the deleted library game `entry` back.
    pub(crate) fn undo_library_game(&mut self, entry: &str, cx: &mut Context<Self>) -> Result<()> {
        let games = self.constructed.clone().ok_or_else(|| anyhow::anyhow!("Constructed needs the Play library."))?;
        let label = games.update(cx, |games, cx| games.restore_game(entry, cx))?;
        self.undo_game = None;
        self.notice = format!("Restored {label}.");
        self.reload_home(cx);
        Ok(())
    }

    /// Home's notice and the delete its Undo would take back, while it shows.
    #[cfg(test)]
    pub(crate) fn home_undo(&self) -> (String, Option<crate::game_view::Deleted>) {
        let undo = self.undo_game.clone().filter(|deleted| deleted.notice == self.notice);
        (self.notice.clone(), undo)
    }

    /// Home's games by ID, and how many files don't read.
    #[cfg(test)]
    pub(crate) fn home_games(&self) -> (Vec<String>, usize) {
        (self.play.games.iter().map(|(_, game)| game.id.clone()).collect(), self.play.broken_games.len())
    }

    /// Opens a saved game of `kind` at its table.
    fn resume_game(&mut self, kind: Games, id: &str, cx: &mut Context<Self>) -> Result<()> {
        let (games, root) = match kind {
            Games::Limited => (self.game.clone(), self.limited().map(Path::to_path_buf)),
            Games::Constructed => (self.constructed.clone(), self.library().map(|l| l.root().to_path_buf())),
        };
        let (Some(games), Some(root)) = (games, root) else { return Ok(()) };
        let game = card::game::store::read(&root, id)?;
        self.show_games(kind, cx);
        games.update(cx, |games, cx| games.open(game, cx))
    }

    /// The Constructed Decks page: the deck builder, mounted with the Play
    /// library ([`DraftView::mount_decks`]); without one, why not.
    pub(super) fn decks_page(&self, cx: &Context<Self>) -> AnyElement {
        if let Some(builder) = &self.deck_builder {
            return builder.clone().into_any_element();
        }
        let error = self.play.error.clone().unwrap_or_else(|| "The Play library isn’t open.".to_owned());
        let folder = match crate::play_library::dir() {
            // slash-ok: a real folder to look at
            Some(dir) => format!("the folder {}", dir.display()),
            None => "the app’s data folder".to_owned(),
        };
        stack()
            .p_4()
            .gap_3()
            .child(ui::page_heading(DECKS_TAB, "Constructed, in the Play library", cx))
            .child(panel(cx).child(heading("The Play library didn’t open")).child(note(error, cx)).child(note(
                format!(
                    "Constructed decks and games are files in the Play library, {folder}. Make sure it can be \
                     created and written to, or set MTG_PLAY_DIR to another folder, then open Play Mode again."
                ),
                cx,
            )))
            .when_some(self.deck_wanted.as_ref(), |el, wanted| {
                el.child(note(
                    match wanted {
                        DeckWanted::New => "You asked for a new deck.".to_owned(),
                        DeckWanted::Open(stem) => format!("You asked for the deck {stem}."),
                    },
                    cx,
                ))
            })
            .into_any_element()
    }
}

/// What Home's list says of a deck beside its name: its cards, sideboard,
/// colors and hints, or why it doesn't read.
pub(super) fn deck_facts(deck: &card::play::DeckSummary) -> String {
    if let Some(error) = &deck.error {
        return error.clone();
    }
    let colors: String = deck.colors.iter().map(|c| c.letter()).collect();
    let mut facts = vec![format!("{} cards", deck.main)];
    if deck.sideboard > 0 {
        facts.push(format!("{} in the sideboard", deck.sideboard));
    }
    // As the Decks page: no color named for a deck with no spells.
    if !colors.is_empty() {
        facts.push(colors);
    } else if deck.is_colorless() {
        facts.push("colorless".to_owned());
    }
    if !deck.hints.is_empty() {
        facts.push(crate::ui::count(deck.hints.len(), "hint", "hints"));
    }
    facts.join("   ·   ")
}
