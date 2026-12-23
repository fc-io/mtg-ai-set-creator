//! The Open Source Licenses tab (Help ▸ Open Source Licenses, and About's
//! link): the app's own licence (`NOTICE`, `LICENSE`) and then
//! `THIRD_PARTY_LICENSES.md` (`script/third-party-licenses`): every crate,
//! font and icon the app is built from with its licence's text. All three
//! are built into the binary, shown as read-only Markdown ([`card::markdown`]
//! blocks), one list item per block, as the file runs to thousands of lines.

use crate::zoom::pt;
use std::ops::Range;
use std::path::{Path, PathBuf};

use card::markdown::{Block, Span};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme;

/// The tab's path: no file, a name of its own in `.mtg/`.
pub const TAB_FILE: &str = ".mtg/licenses";

const THIRD_PARTY: &str = include_str!("../../../THIRD_PARTY_LICENSES.md");
const LICENSE: &str = include_str!("../../../LICENSE");
const NOTICE: &str = include_str!("../../../NOTICE");

/// The widest the text runs, as in a reader.
const MAX_WIDTH: f32 = 760.;

/// The page: the third-party file's title, the app's own name, notice and
/// licence under it, the rest of the file, and the licence's full text last.
pub fn document() -> String {
    let (title, rest) = THIRD_PARTY.split_once('\n').unwrap_or(("# Open Source Licenses", THIRD_PARTY));
    let (name, notice) = NOTICE.split_once('\n').unwrap_or(("", NOTICE));
    format!(
        "{title}\n\n## {name}\n\n```text\n{}\n```\n\nLicensed under the Apache License 2.0, in full at the end of \
         this page.\n{rest}\n\n## Apache License 2.0\n\n```text\n{}\n```\n",
        notice.trim(),
        LICENSE.trim_end()
    )
}

pub struct LicensesView {
    path: PathBuf,
    blocks: Vec<Block>,
    list: ListState,
}

impl LicensesView {
    pub fn new(root: &Path) -> Self {
        let blocks = card::markdown::parse(&document());
        let list = ListState::new(blocks.len(), ListAlignment::Top, px(1000.));
        Self { path: root.join(TAB_FILE), blocks, list }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    #[cfg(test)]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    fn render_item(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let block = self.render_block(ix, &self.blocks[ix], cx);
        div()
            .max_w(pt(MAX_WIDTH))
            .px_8()
            .pb_3()
            .when(ix == 0, |el| el.pt_6())
            .when(ix + 1 == self.blocks.len(), |el| el.pb_8())
            .text_size(rems(0.9375))
            .line_height(relative(1.55))
            .text_color(theme::colors(cx).text)
            .child(block)
            .into_any_element()
    }

    fn render_block(&self, ix: usize, block: &Block, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        match block {
            Block::Heading { level, spans } => div()
                .when(*level <= 2, |el| el.pt_2())
                .when(*level == 1, |el| el.pb_1().border_b_1().border_color(colors.border_variant))
                .text_size(match level {
                    1 => rems(1.6),
                    2 => rems(1.25),
                    _ => rems(1.05),
                })
                .line_height(relative(1.25))
                .font_weight(if *level <= 2 { FontWeight::BOLD } else { FontWeight::SEMIBOLD })
                .child(render_spans(ix, spans, cx))
                .into_any_element(),
            Block::Paragraph(spans) | Block::Quote(spans) => {
                div().child(render_spans(ix, spans, cx)).into_any_element()
            }
            Block::Item { depth, spans, .. } => div()
                .flex()
                .flex_row()
                .gap_2()
                .pl(pt(4. + *depth as f32 * 20.))
                .child(div().flex_none().min_w(pt(14.)).text_color(colors.text_muted).child("•"))
                .child(div().flex_1().min_w_0().child(render_spans(ix, spans, cx)))
                .into_any_element(),
            Block::Rule => div().h(px(1.)).my_2().bg(colors.border_variant).into_any_element(),
            Block::Code(code) => div()
                .p_3()
                .rounded(pt(6.))
                .bg(colors.element_background)
                .font_family(theme::BUFFER_FONT_FAMILY)
                .text_size(rems(0.8125))
                .line_height(relative(1.4))
                .child(SharedString::from(code.clone()))
                .into_any_element(),
            Block::Image { alt, .. } => div().text_color(colors.text_muted).child(alt.clone()).into_any_element(),
        }
    }
}

/// One block's text, styled, its web links clickable.
fn render_spans(ix: usize, spans: &[Span], cx: &App) -> AnyElement {
    let colors = theme::colors(cx);
    let mut text = String::new();
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let mut links: Vec<(Range<usize>, String)> = Vec::new();
    for span in spans {
        let start = text.len();
        text.push_str(&span.text);
        let range = start..text.len();
        let mut style = HighlightStyle::default();
        if span.bold {
            style.font_weight = Some(FontWeight::BOLD);
        }
        if span.italic {
            style.font_style = Some(FontStyle::Italic);
        }
        if span.code {
            style.background_color = Some(colors.element_background);
            style.color = Some(colors.text_accent);
        }
        if let Some(url) = span.link.as_ref().filter(|url| url.starts_with("https://")) {
            style.color = Some(colors.text_accent);
            style.underline = Some(UnderlineStyle { thickness: px(1.), color: Some(colors.text_accent), wavy: false });
            links.push((range.clone(), url.clone()));
        }
        if style != HighlightStyle::default() && !range.is_empty() {
            highlights.push((range, style));
        }
    }
    let styled = StyledText::new(text).with_highlights(highlights);
    if links.is_empty() {
        return styled.into_any_element();
    }
    let (ranges, urls): (Vec<_>, Vec<_>) = links.into_iter().unzip();
    InteractiveText::new(("licenses-text", ix), styled)
        .on_click(ranges, move |ix, _, cx| cx.open_url(&urls[ix]))
        .into_any_element()
}

impl Render for LicensesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("licenses-view")
            .size_full()
            .bg(theme::colors(cx).editor_background)
            .child(list(self.list.clone(), cx.processor(|this, ix, _, cx| this.render_item(ix, cx))).size_full())
    }
}

#[cfg(test)]
mod tests {
    use card::markdown::Block;

    use super::document;

    #[test]
    fn the_page_has_the_apps_licence_first_then_every_crate_and_font() {
        let page = document();
        let blocks = card::markdown::parse(&page);
        let headings: Vec<_> = blocks
            .iter()
            .filter_map(|block| match block {
                Block::Heading { level, spans } => {
                    Some((*level, spans.iter().map(|s| s.text.as_str()).collect::<String>()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(headings[0], (1, "Open Source Licenses".to_string()));
        assert_eq!(headings[1].0, 2);
        assert!(page.contains("Copyright 2026 Fredrik Carlsson"), "the NOTICE");
        assert!(page.contains("Apache License\n                           Version 2.0, January 2004"), "the LICENSE");
        for heading in ["Rust crates", "Fonts and icons", "MIT License (MIT)", "IBM Plex Sans", "Lucide icons"] {
            assert!(headings.iter().any(|(_, text)| text == heading), "{heading} in {headings:?}");
        }
        // Every licence text is a whole code block: no fence inside one.
        assert!(blocks.iter().filter(|block| matches!(block, Block::Code(_))).count() > 100);
    }

    /// The file lists the crates of today's Cargo.lock: a crate updated or
    /// added since asks for `script/third-party-licenses` again.
    #[test]
    fn third_party_licenses_match_cargo_lock() {
        let lock = include_str!("../../../Cargo.lock");
        let mut locked = std::collections::HashSet::new();
        let mut name = "";
        for line in lock.lines() {
            if let Some(value) = line.strip_prefix("name = \"") {
                name = value.trim_end_matches('"');
            } else if let Some(version) = line.strip_prefix("version = \"") {
                locked.insert(format!("{name} {}", version.trim_end_matches('"')));
            } else if let Some(source) = line.strip_prefix("source = \"git+") {
                // A crate from git (our gpui-base fork) says where from.
                let source = format!("(from git+{})", source.trim_end_matches('"'));
                assert!(super::THIRD_PARTY.contains(&source), "{name} {source}: run script/third-party-licenses");
            }
        }
        let listed: Vec<&str> = super::THIRD_PARTY
            .lines()
            .filter_map(|line| line.strip_prefix("**Used by:** "))
            .flat_map(|crates| crates.split(", "))
            .map(|krate| krate.split(" (from ").next().unwrap())
            .collect();
        assert!(listed.len() > 500, "{}", listed.len());
        let stale: Vec<_> = listed.iter().filter(|krate| !locked.contains(**krate)).collect();
        assert!(stale.is_empty(), "not in Cargo.lock, run script/third-party-licenses: {stale:?}");
        // The app's own dependencies, at their locked versions.
        let manifest = include_str!("../Cargo.toml");
        let deps = manifest.split("[dependencies]").nth(1).unwrap().split("\n[").next().unwrap();
        for dep in deps.lines().filter_map(|line| line.split_once(" = ").map(|(name, _)| name.trim())) {
            let dep = dep.split('.').next().unwrap();
            if dep.starts_with('#') || ["card", "card_render", "print", "mse", "sync"].contains(&dep) {
                continue;
            }
            let version = locked.iter().filter(|krate| krate.split(' ').next() == Some(dep)).collect::<Vec<_>>();
            assert!(
                version.iter().any(|krate| listed.contains(&krate.as_str())),
                "{dep} {version:?} isn't listed: run script/third-party-licenses"
            );
        }
    }
}
