//! Play Mode's start and its two modes. The start screen offers only
//! **Limited** and **Constructed**; each mode has its own menu (the row of
//! tabs at the top, [`DraftView::menu`]). Limited's New event lists the
//! formats, each opening its own setup page ([`super::setup`]).
//! Constructed is entered through [`DraftView::open_constructed_mode`],
//! the one entry point its view hangs on.
use super::pages::{heading, note, panel, row, stack};
use super::*;

/// Play Mode's two modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// One set: Booster draft, Sealed and Arena, and their games.
    Limited,
    /// Decks from several sets, and their games.
    Constructed,
}

/// A Limited format as New event lists it: its title and, where players
/// may not know it, what it is.
pub(super) const FORMATS: [(Format, &str, Option<&str>); 3] = [
    (Format::Booster, "Booster draft", None),
    (Format::Sealed, "Sealed", None),
    (Format::Arena, "Arena", Some("Choose one of three cards, 45 times. No passing.")),
];

/// A format's title, as New event and its setup page name it.
pub(super) fn title(format: Format) -> &'static str {
    FORMATS.iter().find(|(f, _, _)| *f == format).map_or("", |(_, title, _)| title)
}

impl DraftView {
    /// The mode the page belongs to; none on the start screen.
    pub(crate) fn mode(&self) -> Option<Mode> {
        match self.page {
            Page::Start => None,
            Page::Decks => Some(Mode::Constructed),
            Page::Game if self.games_of == sets::Games::Constructed => Some(Mode::Constructed),
            _ => Some(Mode::Limited),
        }
    }

    /// Where Help ▸ Keyboard Shortcuts opens from this page.
    pub(crate) fn shortcuts_part(&self) -> crate::shortcuts::Part {
        use crate::shortcuts::Part;
        match (self.page, self.mode()) {
            (Page::Game, _) => Part::Gameplay,
            (_, Some(Mode::Limited)) => Part::Limited,
            (_, Some(Mode::Constructed)) => Part::Constructed,
            (_, None) => Part::Common,
        }
    }

    /// The start screen: Limited or Constructed.
    pub(crate) fn open_start(&mut self, cx: &mut Context<Self>) {
        self.leave_games(cx);
        self.navigate(Page::Start);
        cx.notify();
    }

    /// Limited, skipping the start screen: its New event, unless Play
    /// Mode is in Limited already (a draft open stays open).
    pub(crate) fn open_limited(&mut self, cx: &mut Context<Self>) {
        if self.mode() != Some(Mode::Limited) {
            self.leave_games(cx);
            self.navigate(Page::Formats);
        }
        cx.notify();
    }

    /// Constructed, skipping the start screen: its view of formats and
    /// decks on the Decks page (`crate::workspace::constructed`).
    pub(crate) fn open_constructed_mode(&mut self, cx: &mut Context<Self>) {
        if self.page != Page::Decks {
            self.leave_games(cx);
            self.navigate(Page::Decks);
            if let Some(view) = &self.constructed_view {
                view.update(cx, |ws, cx| ws.sync_game_visibility(true, cx));
            }
            // The keys go to its workspace.
            if let (Some(view), Some(window)) = (self.constructed_view.clone(), self.window) {
                cx.defer(move |cx| {
                    window.update(cx, |_, window, cx| view.focus_handle(cx).focus(window, cx)).ok();
                });
            }
        }
        cx.notify();
    }

    /// Opens Play Mode in `mode`, or on the start screen.
    pub(crate) fn open_mode(&mut self, mode: Option<Mode>, cx: &mut Context<Self>) {
        match mode {
            None => self.open_start(cx),
            Some(Mode::Limited) => self.open_limited(cx),
            Some(Mode::Constructed) => self.open_constructed_mode(cx),
        }
    }

    /// New event's format chosen: its setup page.
    pub(super) fn choose_format(&mut self, format: Format, cx: &mut Context<Self>) {
        self.format = format;
        self.navigate(Page::Setup);
        cx.notify();
    }

    /// The menu of the page's mode: its tabs, each the page it opens and
    /// its label. The start screen has none.
    pub(super) fn menu(&self) -> Vec<(Page, &'static str)> {
        match self.mode() {
            None => vec![],
            Some(Mode::Limited) => {
                let mut tabs = vec![(Page::History, if self.current.is_some() { "← Home" } else { "Home" })];
                if let Some(d) = &self.current {
                    tabs.push((Page::Table, if d.complete() { "Deck builder" } else { "Draft table" }));
                    if d.revealed {
                        tabs.push((Page::Results, "Results"));
                        if d.deal.format != Format::Sealed {
                            tabs.push((Page::Replay, "Replay"));
                        }
                    }
                    return tabs;
                }
                tabs.push((Page::Formats, "New event"));
                if self.limited().is_some() {
                    tabs.extend([(Page::Rank, "Pick order"), (Page::Analytics, "Set analytics")]);
                }
                if self.game.is_some() {
                    tabs.push((Page::Game, "Games"));
                }
                tabs
            }
            Some(Mode::Constructed) => {
                // Home: back to the start screen; Decks: the formats and decks.
                let mut tabs = vec![(Page::Start, "← Home"), (Page::Decks, "Decks")];
                if self.constructed.is_some() {
                    tabs.push((Page::Game, "Games"));
                }
                tabs
            }
        }
    }

    /// Whether `page`'s tab is the one shown as active: New event's for
    /// a format's setup page too.
    pub(super) fn tab_active(&self, page: Page) -> bool {
        self.page == page || (page == Page::Formats && self.page == Page::Setup)
    }

    /// Goes to `page` from its tab in the menu.
    pub(super) fn open_tab(&mut self, page: Page, cx: &mut Context<Self>) {
        match (page, self.mode()) {
            (Page::Game, Some(Mode::Limited)) => self.open_games(cx),
            (Page::Game, _) => self.open_constructed_games(cx),
            (Page::Start, _) => self.open_start(cx),
            (Page::Decks, _) => self.open_constructed_mode(cx),
            _ if self.page != page => {
                self.leave_games(cx);
                self.navigate(page);
            }
            _ => {}
        }
    }

    /// The start screen: the two modes, nothing else.
    pub(super) fn start_page(&self, cx: &Context<Self>) -> Div {
        let mut choices = row().items_stretch().gap_3();
        for (mode, label) in [(Mode::Limited, "Limited"), (Mode::Constructed, "Constructed")] {
            let id = match mode {
                Mode::Limited => "mode-limited",
                Mode::Constructed => "mode-constructed",
            };
            choices = choices.child(
                choice(id, label, None, cx)
                    .on_click(cx.listener(move |v, _, _, cx| v.open_mode(Some(mode), cx)))
                    .test_support(),
            );
        }
        stack().gap_4().child(ui::page_heading("Play Mode", "Choose what to play", cx)).child(choices)
    }

    /// Limited's New event: only the formats, each to its setup page.
    pub(super) fn formats_page(&self, cx: &Context<Self>) -> Div {
        let mut choices = row().items_stretch().gap_3();
        for (i, (format, label, caption)) in FORMATS.into_iter().enumerate() {
            choices = choices.child(
                choice(("format", i), label, caption, cx)
                    .on_click(cx.listener(move |v, _, _, cx| v.choose_format(format, cx)))
                    .test_support(),
            );
        }
        stack().gap_4().child(ui::page_heading("New event", "Choose a format", cx)).child(choices)
    }
}

/// A large choice of the start screen or New event: its title, and what
/// it is when it says.
fn choice(id: impl Into<ElementId>, label: &'static str, caption: Option<&'static str>, cx: &App) -> Stateful<Div> {
    let c = theme::colors(cx);
    let mut el = panel(cx)
        .id(id)
        .flex_1()
        .min_w(pt(205.))
        .max_w(pt(340.))
        .p_4()
        .cursor_pointer()
        .hover(|h| h.border_color(c.text_accent).bg(c.ghost_element_hover))
        .child(row().justify_between().child(heading(label)).child(div().text_color(c.text_accent).child("→")));
    if let Some(caption) = caption {
        el = el.child(note(caption, cx));
    }
    el
}
