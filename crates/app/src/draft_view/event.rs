//! A saved event as Limited's tree lists it (`workspace/limited/`): read
//! from its file, one at a time, so that one that doesn't read is named and
//! the others still show. Only your own side of it is told: never what the
//! other seats picked or built.
use super::*;

/// What the tree says of an event.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct EventSummary {
    pub id: String,
    /// "Draft · Dec 29, 16:51", its tab's name without the date.
    pub name: String,
    pub title: String,
    /// "Booster draft · Draft night".
    pub deal: String,
    /// How far it is: "22/45", "build" (no build saved yet) or "done".
    pub state: String,
    /// What the row has no room for, a line each.
    pub facts: String,
    pub unfinished: bool,
    pub closed: bool,
    /// Every card is picked.
    pub complete: bool,
    pub format: Format,
    pub excluded: bool,
    /// Something was picked or dealt to rank by.
    pub ranks: bool,
    /// Your saved builds, by their number.
    pub builds: usize,
    /// The most costly card you drafted ([`Draft::signature_card`]), as
    /// dealt; none before your first pick.
    pub signature: Option<std::sync::Arc<card::Card>>,
    /// Why it can't be read; the rest but `id` and the names is empty then.
    pub problem: Option<String>,
}

/// A format, as an event's name has it.
fn format_name(format: Format) -> &'static str {
    match format {
        Format::Booster => "Draft",
        Format::Sealed => "Sealed",
        Format::Arena => "Arena",
    }
}

/// When the event `id` began, by the reader's clock.
fn began(id: &str) -> Option<chrono::DateTime<chrono::Local>> {
    let micros = id.split('-').next()?.parse::<i64>().ok()?;
    Some(chrono::DateTime::from_timestamp_micros(micros)?.with_timezone(&chrono::Local))
}

/// An event's name with its date (the year, when it isn't this one's), and
/// its tab's with the time alone.
fn names(what: &str, id: &str) -> (String, String) {
    use chrono::Datelike as _;
    let Some(began) = began(id) else { return (format!("{what} · {id}"), format!("{what} · {id}")) };
    let date = match began.year() == chrono::Local::now().year() {
        true => "%b %-d, %H:%M",
        false => "%b %-d %Y, %H:%M",
    };
    (format!("{what} · {}", began.format(date)), format!("{what} · {}", began.format("%H:%M")))
}

impl EventSummary {
    pub(crate) fn of(d: &Draft) -> EventSummary {
        let (name, title) = names(format_name(d.deal.format), &d.id);
        let picked = d.pool(0).len();
        let builds = d.builds.iter().filter(|build| build.seat == 0).count();
        let state = match (d.complete(), builds) {
            (false, _) => format!("{picked}/{}", d.deal.picks_per_seat()),
            (true, 0) => "build".into(),
            (true, _) => "done".into(),
        };
        let deal = format!("{} · {}", d.deal.format.label(), d.deal.name);
        let mut facts = vec![
            deal.clone(),
            pages::stamp(&d.id),
            match d.deal.format {
                Format::Sealed => format!("{picked} cards in pool"),
                _ => format!("{picked} / {} picks", d.deal.picks_per_seat()),
            },
            bots::opponents_label(d),
            format!("Seed {}", d.deal.seed),
        ];
        if d.excluded {
            facts.push("Excluded from rankings".into());
        }
        EventSummary {
            id: d.id.clone(),
            name,
            title,
            deal,
            state,
            facts: facts.join("\n"),
            unfinished: d.unfinished(),
            closed: d.closed,
            complete: d.complete(),
            format: d.deal.format,
            excluded: d.excluded,
            ranks: d.complete() || !d.picks.is_empty(),
            builds,
            signature: d.signature_card().map(|id| std::sync::Arc::new(d.deal.card(id).clone())),
            problem: None,
        }
    }

    /// What the tab of an event that can't be read is named.
    pub(crate) fn title_of(id: &str) -> String {
        names("Event", id).1
    }

    /// The saved event `id` of the set at `root`; none once it is gone.
    pub(crate) fn read(root: &Path, id: &str) -> Option<EventSummary> {
        match store::read(root, id) {
            Ok(d) => Some(Self::of(&d)),
            Err(_) if !root.join("drafts").join(format!("{id}.json")).exists() => None,
            Err(err) => {
                eprintln!("mtg-ai-set-creator: drafts/{id}.json: {err:#}");
                let (name, title) = names("Event", id);
                let problem = Some(format!("drafts/{id}.json can't be read: {err:#}"));
                Some(EventSummary { id: id.to_owned(), name, title, problem, ..Self::default() })
            }
        }
    }
}

impl DraftView {
    /// A lobby's pane that took up an event another tab has: the lobby
    /// again.
    pub(crate) fn back_to_lobby(&mut self, cx: &mut Context<Self>) {
        self.navigate(Page::Lobby);
        cx.notify();
    }
}

impl DraftView {
    /// The lobby of a pane, with the deal of the saved event `id`: Same
    /// Packs.
    pub(crate) fn same_packs(&mut self, id: &str, cx: &mut Context<Self>) -> Result<()> {
        let d = store::read(&self.root, id).map_err(|_| anyhow::anyhow!("That event is gone."))?;
        self.deal_again(&d.deal);
        cx.notify();
        Ok(())
    }
}

/// What the workspace's tests press and see in a pane.
#[cfg(test)]
impl DraftView {
    pub(crate) fn pane_part(&self) -> Option<Part> {
        Some(self.shown_part())
    }

    pub(crate) fn start_now(&mut self, cx: &mut Context<Self>) {
        self.start(cx).unwrap();
    }

    pub(crate) fn pick_now(&mut self, id: Id, cx: &mut Context<Self>) {
        self.choose(id, true, cx).unwrap();
    }

    pub(crate) fn add_land_now(&mut self, index: usize, cx: &mut Context<Self>) {
        self.edit_deck(cx, |b| b.add_basics(true, index, 1)).unwrap();
    }

    pub(crate) fn go_on_with_event(&mut self, id: &str, cx: &mut Context<Self>) {
        self.open_saved(id, cx).unwrap();
        cx.notify();
    }

    /// What answers the LLM bots of the event in this pane.
    pub(crate) fn script_bots(&mut self, script: bots::Script, cx: &mut Context<Self>) {
        self.on_desk(cx, |v, _| v.script = Some(script));
    }

    pub(crate) fn bots_paused(&self) -> bool {
        self.paused
    }

    pub(crate) fn page_error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub(crate) fn lobby_deal(&self) -> Option<&Deal> {
        self.preview.as_ref()
    }

    pub(crate) fn events_listed(&self) -> usize {
        self.history.len()
    }
}

/// Changes the saved event `id` of the set at `root`, on its desk when a
/// pane has it open ([`pane`]): Close, Reopen, Exclude from Rankings.
pub(crate) fn change_event(
    root: &Path,
    id: &str,
    cx: &mut App,
    edit: impl FnOnce(&mut Draft) -> Result<()>,
) -> Result<()> {
    pane::change_event(&card::platform::canonical_or_same(root), id, cx, edit)
}

/// Closes the unfinished event `id`: out of the list, the rankings and the
/// games' decks until it is reopened.
pub(crate) fn close_event(root: &Path, id: &str, cx: &mut App) -> Result<()> {
    change_event(root, id, cx, close)
}

pub(super) fn close(d: &mut Draft) -> Result<()> {
    ensure!(d.unfinished(), "A finished draft stays: exclude it from the rankings instead.");
    d.closed = true;
    Ok(())
}
