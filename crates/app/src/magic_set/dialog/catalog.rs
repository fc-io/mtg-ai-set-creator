//! Preferences in the set picker, not a separate database setup step.
use super::super::jobs::library;
use super::*;
use crate::{
    theme,
    ui::{note, small_button},
};
use gpui_kit::prelude::FluentBuilder as _;

impl MagicSets {
    pub(super) fn import_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let lib = library(cx).filter(|lib| lib.supported())?;
        let c = theme::colors(cx);
        let row = || div().flex().flex_row().items_center().gap_2();
        let first = lib.details.is_none();
        let active = lib.busy();
        let waiting = super::super::jobs::waiting_for_data(cx);
        let label = if let Some(progress) = lib.progress() {
            progress
        } else if first {
            let size = if lib.tags { "245 MB" } else { "224 MB" };
            format!("First import: about {size} once, shared by all sets.")
        } else {
            let language = card::lang::english_name(&lib.preferences.language);
            let art = if lib.preferences.art { "art after import" } else { "art on demand" };
            format!("{language} · {art} · Card data {}", lib.details.as_ref()?.manifest.date())
        };
        let mut bar = row().child(div().min_w_0().flex_1().child(note(label, cx)));
        if active {
            bar = bar.child(
                small_button("data-stop", "Stop download", cx)
                    .debug_selector(|| "data-stop".into())
                    .on_click(cx.listener(|_, _, _, cx| jobs(cx).read(cx).catalog.cancel())),
            );
        } else {
            if waiting || (first && lib.message.is_some() && self.asked.len() > download::NAMES_A_SEARCH) {
                bar =
                    bar.child(small_button("data-retry", "Retry", cx).debug_selector(|| "data-retry".into()).on_click(
                        cx.listener(|_, _, _, cx| {
                            jobs(cx).update(cx, |jobs, cx| {
                                if jobs.list.iter().any(|j| matches!(j.state, State::AwaitingData(_))) {
                                    jobs.resume_data(cx);
                                } else {
                                    jobs.install_catalog(cx);
                                }
                            })
                        }),
                    ));
            } else if let Some(data) = &lib.details
                && !lib.checking
                && lib.selected().is_some_and(|list| list != data.manifest)
            {
                let bytes = lib.bytes().unwrap_or_default();
                let title =
                    if bytes == 0 { "Remove tags".into() } else { format!("Update · {:.1} MB", bytes as f64 / 1e6) };
                bar = bar.child(
                    small_button("data-update", title, cx)
                        .debug_selector(|| "data-update".into())
                        .on_click(cx.listener(|_, _, _, cx| jobs(cx).update(cx, |jobs, cx| jobs.install_catalog(cx)))),
                );
            }
            let title = if self.import_options { "Hide options" } else { "Import options" };
            bar = bar.child(
                small_button("import-options", title, cx).debug_selector(|| "import-options".into()).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.import_options = !this.import_options;
                        cx.notify();
                    }),
                ),
            );
        }
        let mut content = div().flex().flex_col().gap_1().child(bar);
        if !active && let Some(message) = &lib.message {
            content = content.child(note(message.clone(), cx));
        }
        if !self.import_options || active {
            return Some(content);
        }
        let tags = if lib.tags { "☑ Art and Oracle tags" } else { "☐ Art and Oracle tags" };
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

        let options = div().id("import-preferences").max_h(px(164.)).overflow_y_scroll().child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(note("Display language for new sets · English fallback and Oracle rules", cx))
                .child(langs)
                .child(
                    row()
                        .child(art_button)
                        .when(lib.available.as_ref().is_none_or(|m| m.tags()), |el| el.child(tag_button)),
                )
                .child(note("Allow about 1.8 GB free for the first import. Use Get Its Art for images later.", cx)),
        );
        Some(content.child(options))
    }
}
