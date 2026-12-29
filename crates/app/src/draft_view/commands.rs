//! What you can do with an event ([`EventCommand`]): the rows of its tab's
//! Commands sidebar, and the event's part of the Limited menu and the
//! command palette (`workspace/limited/actions.rs`), which all ask
//! [`DraftView::can`] and go through [`DraftView::run_command`].
use super::event_tab::EventView;
use super::play::Target;
use super::*;
use crate::card_tab::sidebar::{command_row, frame, section_header};
use crate::workspace::resize;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventCommand {
    PickMain,
    PickSide,
    Watch,
    HideDeck,
    PauseBots,
    ResumeBots,
    FinishWithoutLlm,
    Close,
    SuggestDeck,
    SuggestLands,
    DrawSeven,
    SaveBuild,
    PlayDeck,
    RevealTable,
    CopyDeckList,
    EditBuild,
    Rebuild,
    FollowCopy,
    EditCard,
    SamePacks,
    Exclude,
}

impl EventCommand {
    const ALL: [EventCommand; 21] = {
        use EventCommand::*;
        [
            PickMain,
            PickSide,
            Watch,
            HideDeck,
            PauseBots,
            ResumeBots,
            FinishWithoutLlm,
            Close,
            SuggestDeck,
            SuggestLands,
            DrawSeven,
            SaveBuild,
            PlayDeck,
            RevealTable,
            CopyDeckList,
            EditBuild,
            Rebuild,
            FollowCopy,
            EditCard,
            SamePacks,
            Exclude,
        ]
    };

    /// Its key on the page ([`DraftView::shortcut`]).
    fn keys(self) -> String {
        match self {
            EventCommand::PickMain => crate::keys::label("enter"),
            EventCommand::PickSide => crate::keys::label("shift-enter"),
            EventCommand::HideDeck => crate::keys::label("d"),
            _ => String::new(),
        }
    }
}

/// What the active tab's event allows now, for the menus; nothing without
/// one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EventCan(Option<u32>);

impl EventCan {
    /// Whether the active tab is an event's.
    pub fn is_event(self) -> bool {
        self.0.is_some()
    }

    pub fn can(self, command: EventCommand) -> bool {
        self.0.is_some_and(|can| can & (1 << command as u32) != 0)
    }
}

/// "Same Packs", as the event's deal is called.
pub(crate) fn same_label(format: Format) -> &'static str {
    if format == Format::Arena { "Same Offers" } else { "Same Packs" }
}

pub(crate) fn exclude_label(format: Format, excluded: bool) -> &'static str {
    match (format, excluded) {
        (Format::Sealed, true) => "Include in Analytics & Arena Offers",
        (Format::Sealed, false) => "Exclude from Analytics & Arena Offers",
        (_, true) => "Include in Rankings",
        (_, false) => "Exclude from Rankings",
    }
}

/// Whether bots still have cards to pick or decks to build.
pub(super) fn bots_due(d: &Draft) -> bool {
    d.has_opponents() && (!d.complete() || (1..d.seats()).any(|seat| d.latest(seat).is_none()))
}

impl DraftView {
    pub(crate) fn event_can(&self) -> EventCan {
        let can = |bits, command: &EventCommand| bits | u32::from(self.can(*command).is_ok()) << *command as u32;
        EventCan(self.event_view().map(|_| EventCommand::ALL.iter().fold(0, can)))
    }

    /// Whether `command` can be done now, or why not.
    pub(crate) fn can(&self, command: EventCommand) -> std::result::Result<(), &'static str> {
        use EventCommand::*;
        let (Some(d), Some(view)) = (&self.current, self.event_view()) else { return Err("Open an event first") };
        let when = |yes: bool, why| if yes { Ok(()) } else { Err(why) };
        let card = self.previewed(d).is_some();
        match command {
            PickMain | PickSide | Watch => match d.turn(0) {
                _ if view != EventView::Draft => Err("Only in the Draft view"),
                _ if command == Watch && d.deal.format != Format::Booster => Err("Only in a Booster draft"),
                Some(turn) => {
                    when(self.focus.is_some_and(|id| turn.offered.contains(&id)), "Select a card in the pack first")
                }
                None if d.complete() => Err("Every card is picked"),
                None => Err("Waiting for the other seats"),
            },
            HideDeck => when(view == EventView::Draft && !d.complete(), "Only beside a pack"),
            PauseBots => when(bots_due(d) && !self.paused, "No bots are at work"),
            ResumeBots => when(bots_due(d) && self.paused, "No bots are paused"),
            FinishWithoutLlm => when(bots_due(d) && self.paused && !d.local, "No LLM bots are paused"),
            Close => when(d.unfinished() && !d.closed, "A finished event stays"),
            SuggestDeck | SaveBuild => when(d.complete(), "Make every pick first"),
            DrawSeven if d.complete() => {
                when(!d.working.main.is_empty() || d.working.basics != [0; 5], "The main deck is empty")
            }
            DrawSeven => Err("Make every pick first"),
            SuggestLands | CopyDeckList if view != EventView::Results => {
                when(!d.working.main.is_empty(), "The main deck is empty")
            }
            CopyDeckList => when(self.shown_build(d).is_some(), "No saved build"),
            SuggestLands => Err("Only while you build"),
            PlayDeck => when(d.latest(0).is_some(), "Save a build first"),
            RevealTable if !d.has_opponents() => Err("You play this event alone"),
            RevealTable if d.revealed => Err("The table is revealed"),
            RevealTable => when(d.complete(), "Make every pick first"),
            EditBuild => when(
                view == EventView::Results && self.seat == 0 && self.shown_build(d).is_some(),
                "Choose a saved build of yours",
            ),
            Rebuild => when(
                view == EventView::Results && self.seat != 0 && !self.busy && !self.paused,
                "Choose a bot's deck; its bots must be done",
            ),
            FollowCopy if d.deal.format != Format::Booster => Err("Only in a Booster draft"),
            FollowCopy => when(view == EventView::Replay && card, "Hover over a card first"),
            EditCard => when(card, "Hover over a card first"),
            SamePacks => when(d.complete() && !d.closed, "Make every pick first"),
            Exclude => when(d.complete() || !d.picks.is_empty(), "Nothing is picked yet"),
        }
    }

    /// What `command` is called for this event.
    fn command_label(&self, d: &Draft, command: EventCommand) -> &'static str {
        use EventCommand::*;
        match command {
            PickMain => "Pick to Main Deck",
            PickSide => "Pick to Sideboard",
            Watch if self.focus.is_some_and(|id| d.watched.contains(&id)) => "Stop Watching",
            Watch => "Watch This Copy",
            HideDeck if self.collapsed => "Show Deck",
            HideDeck => "Hide Deck",
            PauseBots => "Pause Bots",
            ResumeBots => "Resume Bots",
            FinishWithoutLlm => "Finish with Non-LLM Bots",
            Close => match d.deal.format {
                Format::Booster => "Close Draft",
                Format::Sealed => "Close Sealed",
                Format::Arena => "Close Arena",
            },
            SuggestDeck => "Suggest Deck",
            SuggestLands => "Suggest Lands",
            DrawSeven => "Draw Seven",
            SaveBuild => "Save Build",
            PlayDeck => "Play This Deck",
            RevealTable => "Reveal Table",
            CopyDeckList => "Copy Deck List",
            EditBuild => "Edit This Build",
            Rebuild if d.local => "Rebuild",
            Rebuild => "Rebuild · 1 AI Call",
            FollowCopy => "Follow This Copy",
            EditCard => "Edit Card",
            SamePacks => same_label(d.deal.format),
            // The whole of it is its tooltip.
            Exclude if d.deal.format == Format::Sealed && d.excluded => "Include in Analytics",
            Exclude if d.deal.format == Format::Sealed => "Exclude from Analytics",
            Exclude => exclude_label(d.deal.format, d.excluded),
        }
    }

    /// Does `command`, from the sidebar, the menu or the palette; the page
    /// says what went wrong.
    pub(crate) fn run_command(&mut self, command: EventCommand, cx: &mut Context<Self>) {
        self.notice.clear();
        let result = match self.can(command) {
            Ok(()) => self.command(command, cx),
            Err(why) => Err(anyhow::anyhow!("{why}.")),
        };
        if let Err(e) = result {
            self.error = Some(format!("{e:#}"));
        }
        cx.notify();
    }

    fn command(&mut self, command: EventCommand, cx: &mut Context<Self>) -> Result<()> {
        use EventCommand::*;
        use play::CardAction;
        let Some(d) = &self.current else { return Ok(()) };
        let (id, excluded) = (d.id.clone(), d.excluded);
        match command {
            PickMain | PickSide => match self.focus {
                Some(card) => self.choose(card, command == PickMain, cx),
                None => Ok(()),
            },
            Watch => match self.focus {
                Some(card) if d.watched.contains(&card) => self.act(Target::Card(card), CardAction::StopWatching, cx),
                Some(card) => self.act(Target::Card(card), CardAction::Watch, cx),
                None => Ok(()),
            },
            HideDeck => {
                self.collapsed = !self.collapsed;
                Ok(())
            }
            PauseBots => {
                self.on_desk(cx, |v, _| v.pause_bots());
                Ok(())
            }
            ResumeBots => {
                self.error = None;
                self.on_desk(cx, |v, cx| v.resume_bots(cx));
                Ok(())
            }
            FinishWithoutLlm => self.finish_without_llm(cx),
            Close => {
                cx.emit(DraftEvent::Close(id));
                Ok(())
            }
            SuggestDeck => {
                self.go_view(event_tab::EventView::Deck, cx);
                self.suggest_deck(cx)
            }
            SuggestLands => crate::deck_sections::Sections::suggest_lands(self, cx),
            DrawSeven => {
                self.go_view(event_tab::EventView::Deck, cx);
                self.draw_seven();
                Ok(())
            }
            SaveBuild => self.finish(cx),
            PlayDeck => self.play_deck(cx),
            RevealTable => self.reveal(cx),
            CopyDeckList => {
                let build = match self.event_view() {
                    Some(EventView::Results) => self.shown_build(d),
                    _ => Some(&d.working),
                };
                if let Some(build) = build {
                    cx.write_to_clipboard(ClipboardItem::new_string(deck::list(d, build)));
                    self.notice = "Deck and sideboard copied.".into();
                }
                Ok(())
            }
            EditBuild => {
                let Some(build) = self.shown_build(d).cloned() else { return Ok(()) };
                self.edit_build(build, cx)?;
                self.go_view(event_tab::EventView::Deck, cx);
                Ok(())
            }
            Rebuild => {
                self.rebuild(cx);
                Ok(())
            }
            FollowCopy | EditCard => {
                let Some(card) = self.previewed(d) else { return Ok(()) };
                let action = if command == FollowCopy { CardAction::Follow } else { CardAction::Edit };
                self.act(Target::Card(card), action, cx)
            }
            SamePacks => {
                cx.emit(DraftEvent::SamePacks(id));
                Ok(())
            }
            Exclude => self.on_desk(cx, |v, cx| {
                v.change_unstepped(cx, |d| {
                    d.excluded = !excluded;
                    Ok(())
                })
            }),
        }
    }

    /// The sidebar's sections in the view shown.
    fn sections(&self, d: &Draft, view: EventView) -> Vec<(&'static str, Vec<EventCommand>)> {
        use EventCommand::*;
        let picking = !d.complete();
        let booster = d.deal.format == Format::Booster;
        let bots = [PauseBots, ResumeBots, FinishWithoutLlm].into_iter().filter(|c| self.can(*c).is_ok());
        let close = d.unfinished().then_some(Close);
        let mut deck = vec![SuggestDeck, SuggestLands, DrawSeven, SaveBuild, PlayDeck];
        deck.extend((d.has_opponents() && !d.revealed).then_some(RevealTable));
        deck.push(CopyDeckList);
        let mut event: Vec<_> = bots.collect();
        event.extend((!picking).then_some(SamePacks));
        event.extend(self.can(Exclude).is_ok().then_some(Exclude));
        event.extend(close);
        match view {
            EventView::Draft if picking => {
                let mut draft = vec![PickMain, PickSide];
                draft.extend(booster.then_some(Watch));
                draft.push(HideDeck);
                // In a draft going on, only what stops it.
                draft.extend(event.into_iter().filter(|command| *command != Exclude));
                vec![("Draft", draft), ("Deck", deck)]
            }
            EventView::Draft | EventView::Deck => vec![("Deck", deck), ("Event", event)],
            EventView::Results => {
                let build = if self.seat == 0 { EditBuild } else { Rebuild };
                vec![("Deck", vec![CopyDeckList, build, PlayDeck]), ("Event", event)]
            }
            EventView::Replay => {
                let mut card = Vec::from_iter(booster.then_some(FollowCopy));
                card.push(EditCard);
                vec![("Card", card), ("Event", event)]
            }
        }
    }

    fn command_rows(&self, d: &Draft, commands: Vec<EventCommand>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = theme::colors(cx);
        let rows = commands.into_iter().map(|command| {
            let (label, keys, off) = (self.command_label(d, command), command.keys(), self.can(command).err());
            let sealed = command == EventCommand::Exclude && d.deal.format == Format::Sealed;
            let tip = off.or(sealed.then(|| exclude_label(d.deal.format, d.excluded)));
            command_row(label.into(), off.is_none(), cx)
                .when_some(tip, |el, tip| el.tooltip(move |window, cx| Tooltip::new(tip).build(window, cx)))
                .when(off.is_none(), |el| {
                    el.hover(|el| el.bg(c.ghost_element_hover))
                        .active(|el| el.bg(c.ghost_element_active))
                        .cursor_pointer()
                        .on_click(cx.listener(move |v, _, _, cx| v.run_command(command, cx)))
                })
                .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(label))
                .when(!keys.is_empty(), |el| {
                    el.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(c.text_placeholder).child(keys))
                })
                .test_support()
                .into_any_element()
        });
        rows.collect()
    }

    /// The Commands sidebar: the card under the pointer, the commands, and
    /// the main deck's curve and colors.
    pub(super) fn commands(&self, d: &Draft, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.event_view()?;
        // The padding (`px_3`) on both sides, and the border.
        let inner = f32::from(resize::sidebar_width(cx)) - 24. * crate::zoom::get(cx) - 2.;
        let card = (view != EventView::Results).then(|| {
            let card = match self.previewed(d) {
                Some(id) => self.card_preview(d, id, inner, window, cx),
                None => div().child(pages::note("Hover over a card to see it here.", cx)),
            };
            div().id("event-card").flex_none().px_3().pt_3().pb_1().child(card).test_support()
        });
        let sections: Vec<Div> = self
            .sections(d, view)
            .into_iter()
            .filter(|(_, commands)| !commands.is_empty())
            .map(|(title, commands)| {
                let rows = self.command_rows(d, commands, cx);
                div().flex_none().flex().flex_col().px_1().child(section_header(title, cx)).children(rows)
            })
            .collect();
        let charts = matches!(view, EventView::Draft | EventView::Deck)
            .then(|| div().flex_none().px_2().pt_3().child(self.charts(d, cx)));
        let sidebar = frame("event-commands", cx).children(card).children(sections).children(charts);
        Some(sidebar.test_support().into_any_element())
    }
}
