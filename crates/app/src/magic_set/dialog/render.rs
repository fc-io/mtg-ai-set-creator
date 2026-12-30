//! Drawing the dialog: the search, the parts of the list, a row a set, the
//! downloads, what is chosen and the buttons.

use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;

use super::*;
use crate::magic_set::jobs::{coming, download_word, on_its_way};
use crate::theme;
use crate::ui::{count, note, small_button};

impl MagicSets {
    fn row(&self, set: &SetInfo, has: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let mine = self.yours_of(&set.code).map(|set| set.code.clone());
        let chosen = self.choose.as_ref().map(|choose| &choose.chosen);
        let picked = self.picked.contains(&set.code)
            || mine.is_some_and(|code| chosen.is_some_and(|chosen| chosen.contains(&code)));
        let own = here(&self.own, &set.code);
        let code = set.code.clone();
        let mut facts = vec![set.code.to_uppercase(), set.year().to_owned(), set.kind()];
        if let Some(cards) = self.cards.as_ref().filter(|cards| cards.wanted.len() > 1) {
            facts.push(format!("has {has} of {} missing cards", cards.wanted.len()));
        }
        let (cards, download) = set.size();
        facts.push(match (set.is_coming(&super::super::today()), set.cards()) {
            (false, _) => cards,
            (true, Some(all)) => format!("not out yet: {} of {all} so far", set.card_count.min(all)),
            (true, None) => format!("not out yet: {} so far", count(set.card_count, "printing", "printings")),
        });
        facts.push(match own {
            Some(own) => format!("on this computer as {}", own.name),
            None if installed_catalog(cx) => "in offline catalog".to_owned(),
            None => download,
        });
        let selector = format!("magic-set {}", set.code);
        let clash = self.codes.get(&set.code).filter(|_| picked && own.is_none());
        let open = own.filter(|_| self.into.is_none() && self.choose.is_none()).map(|own| own.path.clone());
        let row = div()
            .id(SharedString::from(format!("magic-set-{}", set.code)))
            .debug_selector(move || selector.clone())
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded(px(4.))
            .when(picked, |el| el.bg(colors.ghost_element_selected))
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .child(div().w(px(16.)).flex_none().text_color(colors.text_accent).child(if picked { "✓" } else { "" }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().child(set.name.clone()))
                    .child(note(facts.join(" · "), cx))
                    .when_some(clash, |el, input| {
                        let why = format!("A set of yours has the code {}. Call this one:", set.code.to_uppercase());
                        el.child(note(why, cx)).child(div().w(px(120.)).child(Input::new(input)))
                    }),
            );
        // Art that was cancelled, or couldn't be had.
        let running = jobs(cx).read(cx).running(&set.code);
        let lacks = own.map(|own| own.path.clone());
        let lacks = lacks.filter(|path| !running && !download::left(path).is_empty());
        let row = row.children(lacks.map(|path| {
            small_button(SharedString::from(format!("art-{}", set.code)), "Get Its Art", cx).on_click(cx.listener(
                move |_, _, _, cx| {
                    cx.stop_propagation();
                    jobs(cx).update(cx, |jobs, cx| jobs.resume(&path, cx));
                },
            ))
        }));
        // Scryfall has more of it than when it was added.
        let grown = own.filter(|_| !running).and_then(|own| {
            let meta = card::project::load_set(&own.path).ok()?;
            card::magic_set::can_update(&meta, set.card_count).then(|| (own.path.clone(), own.code.clone()))
        });
        let row = row.children(grown.map(|(path, code)| {
            let info = set.clone();
            let update = small_button(SharedString::from(format!("update-{}", set.code)), "Update Set", cx);
            update.debug_selector(|| "magic-update".into()).on_click(cx.listener(move |_, _, _, cx| {
                cx.stop_propagation();
                let (info, code, path) = (info.clone(), code.clone(), path.clone());
                jobs(cx).update(cx, |jobs, cx| jobs.update(info, code, path, cx));
            }))
        }));
        match open {
            Some(path) => {
                let open = small_button(SharedString::from(format!("open-{}", set.code)), "Open", cx);
                row.child(open.on_click(cx.listener(move |_, _, _, cx| cx.emit(MagicSetEvent::Open(path.clone())))))
            }
            None => row.on_click(cx.listener(move |this, _, window, cx| this.toggle(&code, window, cx))),
        }
    }

    fn render_job(&self, ix: usize, code: String, say: String, state: &State, cx: &mut Context<Self>) -> Div {
        let (label, act): (_, fn(&mut Jobs, &str, &mut Context<Jobs>)) = match state {
            State::Running | State::Waiting => ("Stop", Jobs::stop),
            State::Stopped | State::Failed(_) => ("Resume", Jobs::again),
            State::Done(_) => ("×", Jobs::dismiss),
        };
        let selector = format!("magic-job {code}");
        let button = small_button(("magic-job", ix), label, cx)
            .debug_selector(move || selector.clone())
            .on_click(cx.listener(move |_, _, _, cx| jobs(cx).update(cx, |jobs, cx| act(jobs, &code, cx))));
        div().flex().flex_row().items_center().gap_2().child(div().flex_1().min_w_0().child(say)).child(button)
    }

    /// The picker's tabs and selected sets. Keep large picks scrollable.
    fn render_choice(&self, choose: &Choose, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let part = |id: &'static str, label: String, part: Part| {
            small_button(id, label, cx)
                .debug_selector(move || id.into())
                .when(choose.part == part, |el| {
                    el.text_color(colors.text_accent)
                        .border_color(colors.border_focused)
                        .bg(colors.ghost_element_selected)
                })
                .on_click(cx.listener(move |this, _, window, cx| this.show_part(part, window, cx)))
        };
        let parts = div()
            .flex()
            .flex_row()
            .gap_1()
            .child(part("part-yours", format!("Your Sets ({})", choose.yours.len()), Part::Yours))
            .child(part("part-magic", "Magic Sets".to_owned(), Part::Magic))
            .child(part("part-formats", "Add Format".to_owned(), Part::Formats));
        let chip = |id: String, label: String| {
            let selector = format!("chip {id}");
            small_button(SharedString::from(format!("chip-{id}")), format!("{label} ×"), cx)
                .debug_selector(move || selector.clone())
        };
        let mut chips = div().flex().flex_row().flex_wrap().gap_1();
        for code in &choose.chosen {
            let name = choose.yours.iter().find(|set| set.code == *code).map_or(code.as_str(), |set| &set.name);
            let code = code.clone();
            chips = chips.child(
                chip(code.clone(), name.to_owned())
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_yours(&code, cx))),
            );
        }
        for code in &self.picked {
            let name = self.info(code).map_or_else(|| code.to_uppercase(), |set| set.name.clone());
            let code = code.clone();
            chips = chips.child(
                chip(code.clone(), name)
                    .on_click(cx.listener(move |this, _, window, cx| this.toggle(&code, window, cx))),
            );
        }
        let mut top = div().flex().flex_col().gap_2().child(parts);
        if !choose.chosen.is_empty() || !self.picked.is_empty() {
            top = top.child(div().id("selected-sets").max_h(px(64.)).overflow_y_scroll().child(chips));
        }
        top
    }

    /// The person's own sets, as rows to tick; those a format lists that
    /// aren't here, with Download.
    fn render_yours(&self, choose: &Choose, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let query = normal(&self.query.read(cx).value());
        let fits = |set: &Yours| {
            let text = format!("{} {}", normal(&set.name), set.code.to_lowercase());
            query.split_whitespace().all(|word| text.contains(word))
        };
        let mut list = div().id("your-sets").flex().flex_col().h(self.list_height).overflow_y_scroll();
        let named = |set: &Yours| Some((set.scryfall.clone()?, set.code.clone(), set.name.clone()));
        let gone: Vec<(String, String, String)> =
            choose.yours.iter().filter(|set| !set.there).filter_map(named).collect();
        let gone: Vec<_> = gone.into_iter().filter(|set| !coming(&set.0, cx)).collect();
        if gone.len() > 1 {
            let label = format!("Download All {}", gone.len());
            let all = small_button("download-all", label, cx).debug_selector(|| "download-all".into());
            list =
                list.child(div().py_1().flex().flex_row().child(
                    all.on_click(cx.listener(move |_, _, _, cx| cx.emit(MagicSetEvent::Download(gone.clone())))),
                ));
        }
        for (ix, set) in choose.yours.iter().filter(|set| fits(set)).enumerate() {
            let picked = choose.chosen.contains(&set.code);
            let (code, selector) = (set.code.clone(), format!("your-set {}", set.code));
            let mut facts = vec![set.code.clone()];
            if set.there {
                facts.push(count(set.cards, "card", "cards"));
            }
            if set.scryfall.is_some() {
                facts.push("Magic set".to_owned());
            }
            if !set.there {
                let on_its_way = set.scryfall.as_ref().and_then(|code| on_its_way(code, cx));
                facts.push(on_its_way.unwrap_or("not downloaded").to_owned());
            }
            let download = (!set.there).then(|| named(set)).flatten().filter(|set| !coming(&set.0, cx)).map(|set| {
                small_button(("download-set", ix), download_word(&set.0, cx), cx)
                    .debug_selector(|| "download-set".into())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.stop_propagation();
                        cx.emit(MagicSetEvent::Download(vec![set.clone()]));
                    }))
            });
            list = list.child(
                div()
                    .id(("your-set", ix))
                    .debug_selector(move || selector.clone())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(px(4.))
                    .when(picked, |el| el.bg(colors.ghost_element_selected))
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .child(div().w(px(16.)).flex_none().text_color(colors.text_accent).child(if picked {
                        "✓"
                    } else {
                        ""
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().child(set.name.clone()))
                            .child(note(facts.join(" · "), cx)),
                    )
                    .children(download)
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_yours(&code, cx))),
            );
        }
        if choose.yours.is_empty() {
            list = list.child(note("No sets of your own yet: pick real ones under Magic Sets.", cx));
        }
        list
    }

    /// Which part of Magic's sets is listed, how old the list is, Refresh.
    fn render_groups(&self, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let groups = [
            ("Regular", Some(Group::Regular)),
            ("Masters", Some(Group::Masters)),
            ("Commander", Some(Group::Commander)),
            ("Promos and Boxes", Some(Group::Extras)),
            ("Show All", None),
        ];
        let mut row = div().flex().flex_row().flex_wrap().items_center().gap_1();
        for (ix, (label, group)) in groups.into_iter().enumerate() {
            let selector = format!("group {label}");
            row = row.child(
                small_button(("magic-group", ix), label, cx)
                    .debug_selector(move || selector.clone())
                    .when(self.group == group, |el| {
                        el.text_color(colors.text_accent).border_color(colors.border_focused)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.group = group;
                        cx.notify();
                    })),
            );
        }
        row.child(div().flex_1()).children(self.age().map(|age| note(age, cx))).child(
            small_button("magic-refresh", "Refresh", cx)
                .debug_selector(|| "magic-refresh".into())
                .on_click(cx.listener(|this, _, window, cx| this.refresh(window, cx))),
        )
    }

    /// What Add or Create will download: "2 sets, up to 40 MB", and the
    /// room there is when that is tight.
    fn to_download(&self) -> Option<String> {
        let sets: Vec<&SetInfo> = self
            .picked
            .iter()
            .filter(|code| here(&self.own, code).is_none())
            .filter_map(|code| self.info(code))
            .collect();
        if sets.is_empty() {
            return None;
        }
        let exact = sets.iter().all(|set| set.cards().is_some());
        let cards: usize = sets.iter().map(|set| set.cards().unwrap_or(set.card_count)).sum();
        let megabytes = (cards * 62_000 / 1_000_000).max(1);
        let sets = count(sets.len(), "set", "sets");
        let mut say = match exact {
            true => format!("To download: {sets}, {cards} cards, about {megabytes} MB."),
            false => format!("To download: {sets}, up to {cards} cards and {megabytes} MB."),
        };
        // Less than 2 GB left after it.
        if let Some(room) = self.room.filter(|room| *room < megabytes as u64 * 1_000_000 + 2_000_000_000) {
            say.push_str(&format!(" Only {} MB are free on the disk.", room / 1_000_000));
        }
        Some(say)
    }
}

impl Render for MagicSets {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.catalog_open {
            return self.render_catalog(window, cx);
        }
        self.offer_name(window, cx);
        // In a low window the list gives way, never the buttons.
        let rest = if self.choose.is_some() { 430. } else { 380. };
        let rest = if self.name.is_some() { rest + 10. } else { rest };
        let rest = if super::super::jobs::library(cx).is_some_and(|lib| lib.supported()) { rest + 36. } else { rest };
        self.list_height = (window.viewport_size().height - px(rest)).clamp(px(90.), px(330.));
        let colors = theme::colors(cx);
        let listed: Vec<(SetInfo, usize)> = self.listed(cx).into_iter().map(|(set, has)| (set.clone(), has)).collect();
        let (shown, tucked): (Vec<_>, Vec<_>) = listed.into_iter().partition(|(set, _)| !self.is_tucked_away(set, cx));
        // With nothing regular to show, the odd ones are shown.
        let (shown, tucked) = if shown.is_empty() { (tucked, Vec::new()) } else { (shown, tucked) };
        let mut list = div().id("magic-sets").flex().flex_col().h(self.list_height).overflow_y_scroll();
        for said in self.said_of_cards() {
            list = list.child(div().py_1().text_color(colors.text_accent).child(said));
        }
        // Those ticked from the start first.
        let (named, rest): (Vec<_>, Vec<_>) = shown.iter().partition(|(set, _)| self.named.contains_key(&set.code));
        let by_year = self.cards.is_none();
        let mut year = String::new();
        for (set, has) in named.into_iter().chain(rest).take(MAX_LISTED) {
            if by_year && set.year() != year {
                year = set.year().to_owned();
                list = list.child(div().px_2().pt_2().text_color(colors.text_muted).child(year.clone()));
            }
            list = list.child(self.row(set, *has, cx));
        }
        if shown.len() > MAX_LISTED {
            list = list.child(note(format!("And {} more: search for one", shown.len() - MAX_LISTED), cx));
        }
        let typed = self.query.read(cx).value().trim().to_owned();
        if shown.is_empty() && self.busy.is_none() && self.error.is_none() {
            list = list.child(note("No set of that name.", cx));
            if !typed.is_empty() {
                let label = format!("Find sets with a card called \u{201c}{typed}\u{201d}");
                list = list.child(
                    div().py_1().child(
                        small_button("magic-find-card", label, cx)
                            .debug_selector(|| "magic-find-card".into())
                            .on_click(cx.listener(|this, _, window, cx| this.find_typed(window, cx))),
                    ),
                );
            }
        }
        if !tucked.is_empty() {
            let label = format!("Show {} more: Commander decks, promos and boxes", tucked.len());
            let more = small_button("magic-more", label, cx).debug_selector(|| "magic-more".into()).on_click(
                cx.listener(|this, _, _, cx| {
                    this.all_kinds = true;
                    cx.notify();
                }),
            );
            list = list.child(div().py_1().child(more));
        }
        let picker = self.choose.take();
        let choosing = picker.is_some();
        let on_yours = picker.as_ref().is_some_and(|choose| choose.part == Part::Yours);
        let formats = picker.as_ref().is_some_and(|choose| choose.part == Part::Formats);
        let title = match (&self.cards, &picker) {
            (_, Some(choose)) => choose.title.clone(),
            (Some(cards), _) => match cards.wanted.as_slice() {
                [one] => format!("Sets With {}", one.name),
                all => format!("Sets With {} Missing Cards", all.len()),
            },
            (None, _) => "Add Magic Set".to_owned(),
        };
        self.choose = picker;
        let waits = self.waits_for(cx);
        let choice = self.choose.take();
        let (top, yours) = match &choice {
            Some(choose) => (Some(self.render_choice(choose, cx)), on_yours.then(|| self.render_yours(choose, cx))),
            None => (None, None),
        };
        let editing = choice.as_ref().is_some_and(|choose| choose.editing.is_some());
        self.choose = choice;
        let groups = (!on_yours && !formats && self.cards.is_none()).then(|| self.render_groups(cx));
        let list = if formats { self.render_formats(cx) } else { yours.unwrap_or(list) };
        let local = super::super::jobs::library(cx).filter(|lib| lib.details.is_some());
        let total = if let Some(lib) = local {
            Some(if lib.preferences.art {
                "Local cards; art downloads separately.".into()
            } else {
                "Local cards; use Get Its Art for images.".into()
            })
        } else {
            self.to_download()
        };
        let lines: Vec<(String, String, State)> =
            jobs(cx).read(cx).list.iter().map(|job| (job.info.code.clone(), job.say(), job.state.clone())).collect();
        let mut running = div().flex().flex_col().gap_1();
        for (ix, (code, say, state)) in lines.into_iter().enumerate() {
            running = running.child(self.render_job(ix, code, say, &state, cx));
        }
        let join = match &self.into {
            Some(format) => format!("The whole set is added to your sets, and joins the format of {format}."),
            None if choosing => match editing {
                true => "New sets are added right away; your decks don't change.".to_owned(),
                false => "You can start right away; sets download in the background.".to_owned(),
            },
            None => "Adds a read-only set. Duplicate the set to edit a copy.".to_owned(),
        };
        let join = if self.download_later {
            "Download later from format.toml. Your decks won’t change.".to_owned()
        } else {
            total.map_or(join.clone(), |total| format!("{total} {join}"))
        };
        let button = match (choosing, editing) {
            (true, true) => "Save".to_owned(),
            (true, false) => "Create Collection".to_owned(),
            _ if self.picked.len() > 1 => format!("Add {} Sets", self.picked.len()),
            _ => "Add Set".to_owned(),
        };
        let say = self.error.clone().or_else(|| self.busy.map(str::to_owned));
        let buttons = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w_0().child(note(waits.clone().unwrap_or(join), cx)))
            .child(
                small_button("magic-close", if choosing { "Cancel" } else { "Close" }, cx)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(MagicSetEvent::Dismiss))),
            )
            .child(
                small_button("magic-add", button, cx)
                    .debug_selector(|| "magic-add".into())
                    .when(waits.is_some(), |el| el.opacity(0.5))
                    .when(waits.is_none(), |el| {
                        el.border_color(colors.border_focused).bg(colors.ghost_element_selected)
                    })
                    .on_click(cx.listener(|this, _, _, cx| match this.choose.is_some() {
                        true => this.finish(cx),
                        false => this.add(cx),
                    })),
            );
        let from = match choosing || installed_catalog(cx) {
            true => "Sets, cards and art come from Scryfall, which has no part in this app.",
            false => {
                "Sets, cards and art come from Scryfall, which has no part in this app. The names typed or missing \
                 are looked up there."
            }
        };
        div()
            .id("magic-sets-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(24.))
            .bg(hsla(0., 0., 0., 0.35))
            .occlude()
            .child(
                div()
                    .debug_selector(move || if choosing { "sets-dialog".into() } else { "magic-sets".into() })
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::key_down))
                    .w(px(620.))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .bg(colors.panel_background)
                    .border_1()
                    .border_color(colors.border)
                    .rounded(px(8.))
                    .shadow_lg()
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(colors.text)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .child(div().flex_1().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title))
                            .children(self.render_name(cx))
                            .when(self.cards.is_some(), |el| {
                                el.child(
                                    small_button("magic-all", "All Sets", cx)
                                        .on_click(cx.listener(|this, _, _, cx| this.show_all(cx))),
                                )
                            }),
                    )
                    .children(top)
                    .children(self.catalog_bar(cx))
                    .children(self.format_summary(cx))
                    .when(formats, |el| {
                        let day = &card::play::official::catalog().updated;
                        el.child(note(format!("Catalog: {day}   ·   App: last format update   ·   Wizards B&R: last list edit"), cx))
                    })
                    .child(Input::new(&self.query))
                    .children(groups)
                    .when_some(say, |el, say| {
                        let color = if self.error.is_some() { colors.error } else { colors.text_muted };
                        el.child(div().text_color(color).child(say)).when(self.error.is_some(), |el| {
                            let wanted = self.asked.clone();
                            el.child(small_button("magic-retry", "Try Again", cx).on_click(
                                cx.listener(move |this, _, window, cx| this.load(wanted.clone(), window, cx)),
                            ))
                        })
                    })
                    .child(list)
                    .when(!jobs(cx).read(cx).list.is_empty(), |el| {
                        el.child(div().id("set-jobs").max_h(px(86.)).overflow_y_scroll().child(running))
                    })
                    .when(!on_yours && !formats, |el| el.child(note(HINT, cx)).child(note(from, cx)))
                    .when(formats, |el| {
                        let text = "Sets come from Scryfall. Switching replaces the previous format’s sets and keeps your other picks.";
                        el.child(note(text, cx))
                    })
                    .child(buttons),
            )
    }
}
