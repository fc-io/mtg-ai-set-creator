//! Offline Scryfall setup, shared by the set and collection pickers.
use super::super::jobs::library;
use super::*;
use crate::{
    theme,
    ui::{note, small_button},
};
use gpui_kit::prelude::FluentBuilder as _;

fn mb(n: u64) -> String {
    format!("{:.1} MB", n as f64 / 1e6)
}

impl MagicSets {
    pub(crate) fn open_catalog(
        &mut self,
        pending: Vec<(String, String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.catalog_open = true;
        self.pending = pending;
        self.focus.focus(window, cx);
        jobs(cx).update(cx, |jobs, cx| jobs.check_catalog(false, cx));
        cx.notify();
    }

    pub(super) fn back_from_catalog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.catalog_open = false;
        self.pending.clear();
        self.query.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    pub(super) fn catalog_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let lib = library(cx).filter(|lib| lib.supported())?;
        let label = if let Some(progress) = lib.progress() {
            progress
        } else if let Some(data) = &lib.details {
            let state = if lib.bytes().unwrap_or_default() > 0 {
                "Update available"
            } else if lib.preferences.art {
                "Art after import"
            } else {
                "Art on demand"
            };
            format!("Offline cards · {} · {state}", data.manifest.date())
        } else {
            "Offline cards · All languages, rulings and optional tags".to_owned()
        };
        let action = if lib.details.is_none() && !lib.busy() { "Set up…" } else { "Manage…" };
        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(div().flex_1().min_w_0().child(note(label, cx)))
                .child(
                    small_button("catalog-open", action, cx)
                        .debug_selector(|| "catalog-open".into())
                        .on_click(cx.listener(|this, _, window, cx| this.open_catalog(Vec::new(), window, cx))),
                ),
        )
    }

    pub(super) fn render_catalog(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = theme::colors(cx);
        let lib = library(cx).expect("A catalog belongs to the download queue");
        let subtitle = match &lib.details {
            Some(info) => format!(
                "{} printings · {} languages · Installed {}",
                info.printings,
                info.languages.len() + 1,
                info.installed
            ),
            None => "Import whole sets and find cards without repeated online searches.".to_owned(),
        };
        let row = || div().flex().flex_row().items_center().gap_2();
        let heading = |text: &'static str| div().pt_2().font_weight(FontWeight::SEMIBOLD).child(text);
        let active = lib.busy();
        let mut content = div()
            .id("catalog-body")
            .max_h((window.viewport_size().height - px(208.)).max(px(100.)))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .pr_2();
        let mut feeds = div().flex().flex_col().gap_1();
        if let Some(list) = lib.available.as_ref().or_else(|| lib.details.as_ref().map(|d| &d.manifest)) {
            for feed in &list.0 {
                let current = lib.details.as_ref().is_some_and(|d| d.manifest.0.contains(feed));
                let included = lib.tags || !feed.kind.ends_with("_tags");
                let state = if !included {
                    "Not selected"
                } else if current {
                    "Installed"
                } else {
                    "Download"
                };
                feeds = feeds.child(
                    row()
                        .when(!included, |el| el.opacity(0.55))
                        .child(div().flex_1().child(feed.title()))
                        .child(
                            div().w(px(100.)).child(note(feed.updated_at.get(..10).unwrap_or_default().to_owned(), cx)),
                        )
                        .child(div().w(px(82.)).child(mb(feed.compressed_size)))
                        .child(div().w(px(100.)).child(note(state, cx))),
                );
            }
        }
        let tags = if lib.tags { "☑ Include both tag files" } else { "☐ Include both tag files" };
        let art = if lib.preferences.art { "☑ Get art after each set" } else { "☐ Get art after each set" };
        let prefs = &lib.preferences;
        let mut langs = div().flex().flex_row().flex_wrap().gap_1();
        let known = lib.details.as_ref().map(|data| data.languages.clone()).unwrap_or_else(|| {
            ["de", "es", "fr", "it", "ja", "ko", "pt", "ru", "zhs", "zht"].map(str::to_owned).to_vec()
        });
        for (i, code) in std::iter::once("en".to_owned()).chain(known).enumerate() {
            let name = match code.as_str() {
                "zhs" => "Simplified Chinese".into(),
                "zht" => "Traditional Chinese".into(),
                "ko" => "Korean".into(),
                "ru" => "Russian".into(),
                "ph" => "Phyrexian".into(),
                "grc" => "Ancient Greek".into(),
                "ar" => "Arabic".into(),
                "he" => "Hebrew".into(),
                "tlh" => "Klingon".into(),
                "qya" => "Quenya".into(),
                "la" => "Latin".into(),
                "sa" => "Sanskrit".into(),
                "dw" => "Dwarvish".into(),
                _ => card::lang::english_name(&code),
            };
            let selected = card::lang::code(&prefs.language) == code;
            let selector = format!("catalog-language {code}");
            langs = langs.child(
                small_button(("catalog-lang", i), name, cx)
                    .debug_selector(move || selector.clone())
                    .when(selected, |el| {
                        el.text_color(c.text_accent).border_color(c.border_focused).bg(c.ghost_element_selected)
                    })
                    .on_click(cx.listener(move |_, _, _, cx| {
                        jobs(cx).update(cx, |jobs, cx| {
                            let mut prefs = jobs.catalog.preferences.clone();
                            prefs.language = code.clone();
                            jobs.catalog.save(prefs);
                            cx.notify();
                        })
                    })),
            );
        }
        let tag_button = small_button("catalog-tags", tags, cx).debug_selector(|| "catalog-tags".into()).on_click(
            cx.listener(|_, _, _, cx| {
                jobs(cx).update(cx, |jobs, cx| {
                    jobs.catalog.tags = !jobs.catalog.tags;
                    cx.notify();
                })
            }),
        );
        let art_button = small_button("catalog-art", art, cx).debug_selector(|| "catalog-art".into()).on_click(
            cx.listener(|_, _, _, cx| {
                jobs(cx).update(cx, |jobs, cx| {
                    let mut prefs = jobs.catalog.preferences.clone();
                    prefs.art = !prefs.art;
                    jobs.catalog.save(prefs);
                    cx.notify();
                })
            }),
        );
        let storage = "Allow about 1.8 GB free while indexing. The app checks dates daily when you browse sets. \
            Downloads require your approval.";
        content = content
            .child(heading("Scryfall data"))
            .child(feeds)
            .when(!active && lib.available.as_ref().is_some_and(|m| m.tags()), |el| el.child(row().child(tag_button)))
            .child(note(storage, cx))
            .child(heading("Display language for new sets"))
            .child(langs)
            .child(note(
                "Printed text where available; English otherwise. Deck checks always use English Oracle rules.",
                cx,
            ))
            .child(heading("Card images"))
            .child(row().child(art_button))
            .child(note("Art is separate. Leave this off to use Get Its Art on individual sets later.", cx));
        let state = lib
            .progress()
            .or_else(|| lib.checking.then(|| "Checking Scryfall…".to_owned()))
            .or_else(|| lib.message.clone())
            .unwrap_or_else(|| {
                if lib.bytes() == Some(0) { "Up to date.".into() } else { "Stored only on this computer.".into() }
            });
        let mut buttons = row()
            .child(
                small_button("catalog-back", "Back", cx)
                    .debug_selector(|| "catalog-back".into())
                    .on_click(cx.listener(|this, _, window, cx| this.back_from_catalog(window, cx))),
            )
            .child(div().flex_1());
        if active {
            buttons = buttons.child(
                small_button("catalog-cancel", "Cancel download", cx)
                    .debug_selector(|| "catalog-cancel".into())
                    .on_click(cx.listener(|_, _, _, cx| jobs(cx).read(cx).catalog.cancel())),
            );
        } else if !lib.checking {
            buttons = buttons.child(
                small_button("catalog-check", "Check for updates", cx)
                    .debug_selector(|| "catalog-check".into())
                    .on_click(cx.listener(|_, _, _, cx| jobs(cx).update(cx, |jobs, cx| jobs.check_catalog(true, cx)))),
            );
            if let Some(list) = lib.selected().filter(|list| lib.details.as_ref().is_none_or(|d| d.manifest != *list)) {
                let size = list.bytes_needed(lib.details.as_ref().map(|d| &d.manifest));
                let title = if size == 0 { "Remove tags".into() } else { format!("Download {}", mb(size)) };
                buttons = buttons.child(
                    small_button("catalog-install", title, cx)
                        .debug_selector(|| "catalog-install".into())
                        .border_color(c.border_focused)
                        .bg(c.ghost_element_selected)
                        .on_click(cx.listener(|_, _, _, cx| jobs(cx).update(cx, |jobs, cx| jobs.install_catalog(cx)))),
                );
            }
            if !self.pending.is_empty() && lib.details.is_some() {
                buttons = buttons.child(
                    small_button("catalog-continue", format!("Add {} sets", self.pending.len()), cx).on_click(
                        cx.listener(|this, _, window, cx| {
                            let pending = std::mem::take(&mut this.pending);
                            this.back_from_catalog(window, cx);
                            jobs(cx).update(cx, |jobs, cx| {
                                for (scryfall, code, name) in pending {
                                    jobs.add(SetInfo { code: scryfall, name, ..Default::default() }, code, cx);
                                }
                            });
                        }),
                    ),
                );
            }
        }
        div()
            .id("catalog-backdrop")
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
                    .debug_selector(|| "offline-catalog".into())
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::key_down))
                    .w(px(620.))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .rounded(px(8.))
                    .shadow_lg()
                    .bg(c.panel_background)
                    .border_1()
                    .border_color(c.border)
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(c.text)
                    .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child("Offline cards"))
                    .child(note(subtitle, cx))
                    .child(content)
                    .child(div().text_color(c.text_accent).child(state))
                    .child(buttons),
            )
    }
}
