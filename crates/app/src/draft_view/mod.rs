//! A draft stays in its own window from opening the first pack to comparing decks.
//! All mutations, including asynchronous bot replies, go through `change`.
use crate::{theme, ui, zoom::pt};
use anyhow::{Result, ensure};
use card::draft::{
    self, Build, Deal, Draft, Format, Id, SEATS, Source, deck,
    ranking::{self, Filter},
    store,
};
use gpui_kit::*;
use std::path::PathBuf;

mod arena;
mod batch;
pub(crate) mod bots;
mod insights;
mod jobs;
mod pages;
mod play;
mod review;
mod table;

pub const TAB_FILE: &str = ".mtg/drafts-view";
pub enum DraftEvent {
    Changed(String),
    Open(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    History,
    Setup,
    Table,
    Results,
    Replay,
    Rank,
    Analytics,
}

pub struct DraftView {
    root: PathBuf,
    keys: FocusHandle,
    format: Format,
    sampling: Filter,
    arena_strength: u8,
    explain_offers: bool,
    pins: Vec<Id>,
    batch: batch::Batch,
    hover: Option<Id>,
    collapsed: bool,
    pool_filter: Option<char>,
    set: card::SetMeta,
    legacy: draft::supply::LegacyTranslations,
    page: Page,
    history: Vec<Draft>,
    current: Option<Draft>,
    sources: Vec<(String, bool)>,
    selected: Option<(String, bool)>,
    preview: Option<Deal>,
    size: usize,
    filter: Filter,
    guided: bool,
    model: Option<String>,
    local: bool,
    job: Option<Task<()>>,
    busy: bool,
    paused: bool,
    epoch: u64,
    error: Option<String>,
    notice: String,
    focus: Option<Id>,
    back: bool,
    seat: usize,
    compare: usize,
    pos: usize,
    version: Option<usize>,
    hand: Vec<play::Draw>,
    scroll: ScrollHandle,
}
impl EventEmitter<DraftEvent> for DraftView {}

impl Focusable for DraftView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.keys.clone()
    }
}

impl DraftView {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let model = bots::model();
        let mut view = Self {
            keys: cx.focus_handle(),
            format: Format::Booster,
            sampling: Filter::Both,
            arena_strength: 100,
            explain_offers: false,
            pins: vec![],
            batch: Default::default(),
            hover: None,
            collapsed: false,
            pool_filter: None,
            set: card::project::load_set(&root).unwrap_or_default(),
            legacy: Default::default(),
            root,
            page: Page::History,
            history: vec![],
            current: None,
            sources: vec![],
            selected: None,
            preview: None,
            size: 15,
            filter: Filter::Human,
            guided: false,
            local: true,
            model,
            job: None,
            busy: false,
            paused: false,
            epoch: 0,
            error: None,
            notice: String::new(),
            focus: None,
            back: false,
            seat: 0,
            compare: 1,
            pos: 0,
            version: None,
            hand: vec![],
            scroll: ScrollHandle::new(),
        };
        view.refresh();
        view
    }
    fn refresh_translations(&mut self) {
        self.legacy = if self.set.locale.is_english() {
            Default::default()
        } else if let Some(d) = &self.current {
            draft::supply::LegacyTranslations::load(&self.root, std::iter::once(&d.deal))
        } else if matches!(self.page, Page::Rank | Page::Analytics) {
            draft::supply::LegacyTranslations::load(&self.root, self.history.iter().map(|d| &d.deal))
        } else {
            Default::default()
        };
    }
    fn shown<'a>(&'a self, d: &'a Draft, id: Id) -> &'a card::Card {
        self.legacy.card(&d.deal, &d.deal.copies[id])
    }
    fn name(&self, d: &Draft, id: Id) -> String {
        crate::card_names::locale(&self.set).full_name(self.shown(d, id))
    }
    pub(crate) fn files_changed(
        &mut self,
        paths: &std::collections::HashSet<PathBuf>,
        set: Option<card::SetMeta>,
        cards_changed: bool,
        cx: &mut Context<Self>,
    ) {
        let refresh_text = set.is_some() || cards_changed;
        if let Some(set) = set {
            self.set = set;
        }
        let folder = self.root.join("drafts");
        let logs = paths.iter().any(|p| p.starts_with(&folder) || folder.starts_with(p));
        if let Some(d) = &self.current {
            if logs && !matches!(store::read(&self.root,&d.id),Ok(ref disk) if disk==d) {
                self.job = None;
                self.epoch += 1;
                self.busy = false;
                self.paused = true;
                self.error =
                    Some("Draft changed outside this window. Reopen it from History before continuing.".into());
            }
        } else if logs || self.page == Page::Setup {
            self.refresh();
            if self.page == Page::Setup && self.selected.is_some() && (!logs || self.format == Format::Arena) {
                self.prepare(self.preview.as_ref().map(|d| d.seed));
            }
        }
        if refresh_text || (logs && self.current.is_none()) {
            self.refresh_translations();
        }
        cx.notify();
    }
    fn refresh(&mut self) {
        self.sources = card::print_run::booster_files(&self.root)
            .into_iter()
            .map(|s| (s, true))
            .chain(card::print_run::runs(&self.root).into_iter().map(|s| (s, false)))
            .collect();
        match store::load(&self.root) {
            Ok(drafts) => self.history = drafts,
            Err(e) => self.error = Some(e.to_string()),
        }
    }
    fn navigate(&mut self, page: Page) {
        self.batch = Default::default();
        self.page = page;
        self.scroll = ScrollHandle::new();
        self.pins.clear();
        self.focus = None;
        self.hover = None;
        self.back = false;
        self.notice.clear();
        self.error = None;
        self.hand.clear();
        self.version = None;
        if matches!(page, Page::History | Page::Setup | Page::Rank | Page::Analytics) {
            self.job = None;
            self.epoch += 1;
            self.busy = false;
            self.current = None;
            self.refresh();
            self.refresh_translations();
        }
        if page == Page::Setup {
            self.model = bots::model();
            self.local = true;
            self.guided = false;
            self.selected = self.sources.first().cloned();
            self.preview = None;
            if self.selected.is_some() {
                self.prepare(self.new_seed());
            }
        }
    }
    pub fn setup(&mut self, stem: String, recipe: bool, cx: &mut Context<Self>) {
        self.navigate(Page::Setup);
        self.selected = Some((stem, recipe));
        self.prepare(self.new_seed());
        cx.notify();
    }
    // A booster recipe has a deliberate seed. A new Arena should deal new
    // choices even if the set has no history yet. Same offers bypasses this.
    fn new_seed(&self) -> Option<u64> {
        (self.format != Format::Booster).then(|| chrono::Utc::now().timestamp_micros() as u64)
    }
    fn prepare(&mut self, seed: Option<u64>) {
        self.error = None;
        self.batch = Default::default();
        self.preview = None;
        if let Some((name, recipe)) = &self.selected {
            let result = match self.format {
                Format::Booster => draft::supply::deal(&self.root, name, *recipe, seed, self.size),
                Format::Sealed => draft::supply::sealed(&self.root, name, *recipe, seed, self.size),
                Format::Arena => draft::supply::arena_with_strength(
                    &self.root,
                    name,
                    *recipe,
                    seed,
                    &self.history,
                    self.sampling,
                    self.arena_strength,
                ),
            };
            match result {
                Ok(d) => self.preview = Some(d),
                Err(e) => self.error = Some(format!("{e:#}")),
            }
        }
    }
    fn changed(&self, cx: &mut Context<Self>) {
        if let Some(d) = &self.current {
            cx.emit(DraftEvent::Changed(format!("drafts/{}.json", d.id)));
        }
    }
    fn start(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let deal = self.preview.clone().ok_or_else(|| anyhow::anyhow!("Select a print run first."))?;
        let guide = if self.guided && deal.format == Format::Booster { self.guide(&deal) } else { vec![] };
        let model = if self.local {
            "Local".to_owned()
        } else {
            bots::model().ok_or_else(|| anyhow::anyhow!("Connect an AI before starting."))?
        };
        let d = Draft { id: store::new_id(), deal, local: self.local, model, guide, ..Draft::default() };
        draft::validate(&d)?;
        store::save(&self.root, &d)?;
        self.activate(d, false);
        self.changed(cx);
        self.drive(cx);
        Ok(())
    }
    fn activate(&mut self, d: Draft, resuming: bool) {
        self.job = None;
        self.epoch += 1;
        self.busy = false;
        self.paused = resuming && !d.local && (!d.complete() || (1..SEATS).any(|s| d.latest(s).is_none()));
        self.format = d.deal.format;
        self.collapsed = false;
        self.pool_filter = None;
        self.seat = 0;
        self.compare = 1;
        self.pos = 0;
        self.navigate(if d.revealed { Page::Results } else { Page::Table });
        self.current = Some(d);
        self.refresh_translations();
    }
    fn change(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Draft) -> Result<()>) -> Result<()> {
        let old = self.current.as_ref().ok_or_else(|| anyhow::anyhow!("Open a draft first."))?;
        let mut d = old.clone();
        edit(&mut d)?;
        draft::validate(&d)?;
        ensure!(
            store::read(&self.root, &d.id)? == *old,
            "Another editor changed this draft. Reopen it from History before continuing."
        );
        store::save(&self.root, &d)?;
        self.current = Some(d);
        self.changed(cx);
        Ok(())
    }
    fn choose(&mut self, id: Id, main: bool, cx: &mut Context<Self>) -> Result<()> {
        self.change(cx, |d| {
            let t = d.turn(0).ok_or_else(|| anyhow::anyhow!("Your pick is already locked."))?;
            d.lock(0, t, id, Source::Human, String::new(), String::new())?;
            if main {
                d.working.main.push(id);
            }
            Ok(())
        })?;
        self.pins.clear();
        self.focus = None;
        self.hover = None;
        self.back = false;
        self.hand.clear();
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.drive(cx);
        Ok(())
    }
    fn edit_deck(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Build)) -> Result<()> {
        self.hand.clear();
        self.notice.clear();
        self.change(cx, |d| {
            edit(&mut d.working);
            Ok(())
        })
    }
    fn finish(&mut self, cx: &mut Context<Self>) -> Result<()> {
        self.change(cx, |d| {
            ensure!(d.complete(), "Finish drafting before saving a build.");
            let mut b = d.working.clone();
            deck::validate(d, &b)?;
            b.assessment = deck::assess(d, &b);
            d.builds.push(b);
            Ok(())
        })?;
        self.notice = "Build saved. You can keep editing or reveal the table.".into();
        Ok(())
    }
}

#[cfg(test)]
mod tests;
