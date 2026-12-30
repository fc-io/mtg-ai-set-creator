//! The sidebar's "Art versions": a thumbnail of every version of the
//! card's art (the images matching its name, `card::art_versions`), the
//! one the card shows highlighted. A click makes a version the one shown;
//! each tile's "print" box puts it in `printed_art` or takes it out;
//! "+ Add version" makes a new one. A tile's × (on hover) asks
//! "Delete v3?" under the tiles, and "Move to Archive" moves the file to the set's archive (Set ▸ Archive…).
//! A right-click on a tile has the same, with Open and Show in Finder
//! (`art_version_menu.rs`).
//! The card parts section uses the same button and question.
//! "Generate art" asks the art backend (named under it) for a new version,
//! which shows as a pulsing tile until it is written; a click on it
//! cancels it, and a failure shows its message in its place.
//! "Generate with Reference" asks for an image and what to use it for;
//! it is grayed out for a backend that takes no images.
//! Above them, under the heading, the style menus (`art_style_menu.rs`).

use crate::zoom::pt;
use std::time::Duration;

use card::art_versions::{self, ArtVersion};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::CardTab;
use super::sidebar::{CardCommand, section_header};
use crate::theme;

const THUMB_WIDTH: Rems = pt(96.);
/// The art box's proportions.
const THUMB_HEIGHT: Rems = pt(70.);

/// The art backend's name, for the sidebar.
pub struct ArtBackendName(pub SharedString);

impl Global for ArtBackendName {}

/// What the sidebar's Generate buttons say about the art backend: what
/// draws ([`crate::art::model_line`]) and how long their images should
/// take ([`crate::art::timing`]).
#[derive(Clone, Debug, Default)]
pub struct ArtBackendInfo {
    pub name: SharedString,
    pub model_line: SharedString,
    pub seconds_per_image: u32,
    pub images_per_minute: Option<f64>,
}

impl Global for ArtBackendInfo {}

impl ArtBackendInfo {
    pub fn of(backend: &dyn crate::art::ArtBackend) -> Self {
        Self {
            name: backend.name().to_string().into(),
            model_line: crate::art::model_line::for_backend(backend).into(),
            seconds_per_image: backend.seconds_per_image(),
            images_per_minute: backend.images_per_minute(),
        }
    }

    /// How long `n` images should take, as many at once as the "images
    /// at once" setting allows: a range, and the longer text for a
    /// tooltip.
    pub fn estimate(&self, n: usize) -> (String, String) {
        let parallel = crate::art::batch::parallel_from_settings().min(n.max(1));
        let history = crate::art::timing::history(&self.name);
        let estimate =
            crate::art::timing::estimate(n, self.seconds_per_image, parallel, self.images_per_minute, &history);
        let what = if n == 1 { "1 image".to_string() } else { format!("{n} images") };
        let range = crate::art::timing::describe_range(estimate.low, estimate.high);
        (range, format!("{what} with {}: {}", self.model_line, estimate.describe()))
    }
}

/// A version of the card's art being generated.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingArt {
    pub job: usize,
    /// The face it is for (0 the front).
    pub face: usize,
    /// The file it will be, relative to the project.
    pub target: String,
    /// Why its job failed.
    pub error: Option<SharedString>,
    /// What it waits on, once it has taken far longer than an image
    /// should ("waiting on Codex 3:12", "waiting for the agent").
    pub wait: Option<SharedString>,
}

impl CardTab {
    /// The art being generated for this card (the workspace's jobs).
    pub fn set_pending_art(&mut self, pending: Vec<PendingArt>, cx: &mut Context<Self>) {
        if pending != self.pending_art {
            self.pending_art = pending;
            cx.notify();
        }
    }

    fn render_pending_art(&self, pending: &PendingArt, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let job = pending.job;
        let number = pending
            .target
            .rsplit('/')
            .next()
            .and_then(|file| file.rsplit_once('.'))
            .map(|(stem, _)| art_versions::split_version(stem).1)
            .unwrap_or(0);
        let failed = pending.error.is_some();
        let tile = div()
            .w(THUMB_WIDTH)
            .h(THUMB_HEIGHT)
            .rounded(pt(3.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .border_1()
            .border_color(if failed { colors.error } else { colors.border });
        let tile = if failed {
            tile.text_color(colors.error).child("Failed").into_any_element()
        } else {
            tile.bg(colors.element_background)
                .text_color(colors.text_muted)
                .text_center()
                .px(pt(4.))
                .child(pending.wait.clone().unwrap_or_else(|| "Generating…".into()))
                .with_animation(
                    SharedString::from(format!("pending-art-{}", pending.target)),
                    Animation::new(Duration::from_millis(1200)).repeat().with_easing(pulsating_between(0.35, 1.0)),
                    |tile, delta| tile.opacity(delta),
                )
                .into_any_element()
        };
        let hint: SharedString = if failed { "Dismiss".into() } else { "Cancel".into() };
        div()
            .id(SharedString::from(format!("pending-art-tile-{}", pending.target)))
            .flex()
            .flex_col()
            .gap(pt(2.))
            .p(pt(3.))
            .rounded(pt(5.))
            .border_1()
            .border_color(transparent_black())
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(CardCommand::DropArtJob(job))))
            .child(tile)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .w(THUMB_WIDTH)
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_muted)
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("v{number}")))
                    .child(div().text_color(colors.text_placeholder).child(hint.clone())),
            )
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            .into_any_element()
    }

    /// A tile's "print" box: whether the version is printed, and a click
    /// that toggles it (not the tile's click, which shows the version).
    fn printed_toggle(&self, number: u32, printed: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        div()
            .id(SharedString::from(format!("print-art-{number}")))
            .flex()
            .flex_row()
            .items_center()
            .gap(pt(4.))
            .w(THUMB_WIDTH)
            .px(px(1.))
            .rounded(pt(3.))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(if printed { colors.text } else { colors.text_placeholder })
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(CardCommand::TogglePrintedArt(number));
            }))
            .child(
                div()
                    .size(pt(10.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(pt(2.))
                    .border_1()
                    .border_color(if printed { colors.border_focused } else { colors.border })
                    .when(printed, |el| {
                        el.bg(colors.border_focused).text_color(colors.background).text_size(pt(8.)).child("✓")
                    }),
            )
            .child("print")
    }

    /// The × over a version's tile (shown while `group` is hovered),
    /// which asks whether to delete `path`.
    pub(super) fn delete_button(
        &self,
        group: &'static str,
        path: &str,
        label: SharedString,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let colors = theme::colors(cx);
        let path = path.to_string();
        div()
            .id(SharedString::from(format!("delete-{path}")))
            .absolute()
            .top(pt(4.))
            .right(pt(4.))
            .size(pt(16.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(pt(3.))
            .bg(colors.panel_background.opacity(0.85))
            .text_size(pt(11.))
            .text_color(colors.text_muted)
            .invisible()
            .group_hover(group, |el| el.visible())
            .hover(|el| el.bg(colors.error).text_color(colors.background))
            .cursor_pointer()
            .on_click(cx.listener(move |tab, _, _, cx| {
                cx.stop_propagation();
                tab.ask_delete(path.clone(), label.clone(), cx);
            }))
            .child("×")
    }

    /// Asks whether to move the version at `path` to the archive, under the
    /// tiles, scrolled into view.
    pub(super) fn ask_delete(&mut self, path: String, label: SharedString, cx: &mut Context<Self>) {
        self.confirm_delete = Some((path, label));
        self.show_confirm.set(true);
        cx.notify();
    }

    /// Scrolls the sidebar down to the question it lies over, once: when
    /// it was just asked and is below what shows.
    fn show_confirm(&self) -> impl IntoElement {
        let (asked, scroll) = (self.show_confirm.clone(), self.sidebar_scroll.clone());
        canvas(
            move |bounds, window, cx| {
                let below = bounds.bottom() + px(8.) - scroll.bounds().bottom();
                if asked.take() && below > px(0.) {
                    let offset = scroll.offset();
                    scroll.set_offset(point(offset.x, offset.y - below));
                    window.defer(cx, |window, _| window.refresh());
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// "Delete v3? Move to Archive · Cancel", when one of `paths` awaits it.
    pub(super) fn delete_confirm<'a>(
        &self,
        mut paths: impl Iterator<Item = &'a str>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (path, label) = self.confirm_delete.clone()?;
        if !paths.any(|candidate| candidate == path) {
            return None;
        }
        let colors = theme::colors(cx);
        let button = |id: &'static str, text: &'static str| {
            div()
                .id(id)
                .px(pt(6.))
                .py(px(1.))
                .rounded(pt(3.))
                .border_1()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .cursor_pointer()
                .child(text)
                .test_support()
        };
        Some(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(pt(4.))
                .mx_1()
                .my_1()
                .px_1()
                .py(pt(3.))
                .rounded(pt(4.))
                .bg(colors.element_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text)
                .relative()
                .child(self.show_confirm())
                .child(format!("Delete {label}?"))
                .child(
                    button("confirm-delete", "Move to Archive")
                        .border_color(colors.error)
                        .text_color(colors.error)
                        .hover(|el| el.bg(colors.error).text_color(colors.background))
                        .on_click(cx.listener(move |tab, _, _, cx| {
                            tab.confirm_delete = None;
                            cx.emit(CardCommand::DeleteFile(path.clone()));
                        })),
                )
                .child(
                    button("cancel-delete", "Cancel")
                        .border_color(colors.border)
                        .text_color(colors.text_muted)
                        .hover(|el| el.bg(colors.ghost_element_hover))
                        .on_click(cx.listener(|tab, _, _, cx| {
                            tab.confirm_delete = None;
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }

    /// A row of the section that runs `command`.
    fn art_row(
        &self,
        id: &'static str,
        label: &'static str,
        command: CardCommand,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let colors = theme::colors(cx);
        // How long it should take, beside it, and what draws, in its
        // tooltip.
        let images = match &command {
            CardCommand::GenerateArt | CardCommand::GenerateWithReference => Some(1),
            _ => None,
        };
        let estimate = images.zip(cx.try_global::<ArtBackendInfo>()).map(|(n, info)| info.estimate(n));
        let tip = estimate.as_ref().map(|(_, tip)| SharedString::from(tip.clone()));
        let locked = images.and_then(|_| crate::ai_gate::hint(crate::ai_gate::Need::Image, cx));
        let (estimate, tip) = if locked.is_some() { (None, None) } else { (estimate, tip) };
        // Its label leaves no room for the time: that is in the tooltip.
        let estimate = estimate.filter(|_| !matches!(command, CardCommand::GenerateWithReference));
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .h(pt(24.))
            .px_2()
            .rounded(pt(4.))
            .text_size(theme::TEXT_UI_SIZE)
            .text_color(colors.text)
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .when(locked.is_none(), |el| el.on_click(cx.listener(move |_, _, _, cx| cx.emit(command.clone()))))
            .child(label)
            .children(estimate.map(|(range, _)| {
                div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(range)
            }))
            .when_some(tip, |el, tip| el.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx)))
            .when_some(locked, |el, hint| crate::ai_gate::lock(el, hint).child(crate::ai_gate::mark(cx)))
            .test_support()
    }

    /// "Generate with Reference": as the rows above it, but grayed out,
    /// its tooltip saying why, when the art backend takes no images.
    fn reference_row(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::photo_dialog::LABEL;
        const ID: &str = "generate-with-reference";
        if self.takes_references || crate::ai_gate::hint(crate::ai_gate::Need::Image, cx).is_some() {
            return self.art_row(ID, LABEL, CardCommand::GenerateWithReference, cx).into_any_element();
        }
        let backend = cx.try_global::<ArtBackendName>().map_or("This art backend".into(), |name| name.0.clone());
        let why = SharedString::from(crate::photo_dialog::refusal(&backend));
        div()
            .id(ID)
            .flex()
            .items_center()
            .h(pt(24.))
            .px_2()
            .text_size(theme::TEXT_UI_SIZE)
            .text_color(theme::colors(cx).text)
            .opacity(0.5)
            .cursor_not_allowed()
            .child(LABEL)
            .tooltip(move |window, cx| Tooltip::new(why.clone()).build(window, cx))
            .test_support()
            .into_any_element()
    }

    /// Reads the versions of the card's art (and its part overrides) from
    /// disk again, after the card changed or files appeared in its folders.
    pub fn refresh_art_versions(&mut self, cx: &mut Context<Self>) {
        let root = self.project.read(cx).root.clone();
        let (versions, lints) = match (&self.card, self.sidebar_card()) {
            (Some(card), Some(face)) => {
                // The art folder read once for both.
                let folders = card::art_match::ArtFolders::new(&root);
                let versions = art_versions::card_versions_in(&folders, &face);
                (versions, card::lint::art::card_art_lints_in(&folders, card))
            }
            _ => (Vec::new(), Vec::new()),
        };
        if versions != self.art_versions || lints != self.art_lints {
            self.art_versions = versions;
            self.art_lints = lints;
            cx.notify();
        }
        self.refresh_parts(cx);
    }

    pub(super) fn render_art_versions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let root = self.project.read(cx).root.clone();
        let (shown, printed) = match &self.sidebar_card() {
            Some(card) => (
                art_versions::primary_number(card, &self.art_versions),
                art_versions::printed_numbers(card, &self.art_versions),
            ),
            None => (None, Vec::new()),
        };
        let face = self.sidebar_face();
        let pending_art: Vec<&PendingArt> = self.pending_art.iter().filter(|pending| pending.face == face).collect();
        let thumbs = self.art_versions.iter().map(|&ArtVersion { number, ref path }| {
            let active = shown == Some(number);
            let is_printed = printed.contains(&number);
            let command = CardCommand::UseArt(path.clone());
            let file = path.rsplit('/').next().unwrap_or(path).to_string();
            let (tab, image) = (cx.weak_entity(), path.clone());
            div()
                .id(SharedString::from(format!("art-version-{path}")))
                .group("art-tile")
                .relative()
                .flex()
                .flex_col()
                .gap(pt(2.))
                .p(pt(3.))
                .rounded(pt(5.))
                .border_1()
                .border_color(if active { colors.border_focused } else { transparent_black() })
                .when(active, |el| el.bg(colors.ghost_element_selected))
                .when(!active, |el| el.hover(|el| el.bg(colors.ghost_element_hover)).cursor_pointer())
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(command.clone())))
                .child(
                    crate::live_image::file_img(root.join(path), cx)
                        .w(THUMB_WIDTH)
                        .h(THUMB_HEIGHT)
                        .rounded(pt(3.))
                        .object_fit(ObjectFit::Cover),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .w(THUMB_WIDTH)
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(if active { colors.text } else { colors.text_muted })
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("v{number}")))
                        .when(active, |el| el.child(div().text_color(colors.text_placeholder).child("shown"))),
                )
                .child(self.printed_toggle(number, is_printed, cx))
                .child(self.delete_button("art-tile", path, format!("v{number}").into(), cx))
                .tooltip(crate::deck_sections::tip(file))
                .test_support()
                .context_menu(move |menu, _, _| super::art_version_menu::version_menu(menu, &tab, number, &image))
                .into_any_element()
        });
        let thumbs: Vec<AnyElement> = thumbs.collect();
        let confirm = self.delete_confirm(self.art_versions.iter().map(|version| version.path.as_str()), cx);
        let pending: Vec<_> = pending_art.iter().map(|pending| self.render_pending_art(pending, cx)).collect();
        // One message per failed job.
        let mut errors: Vec<(usize, SharedString)> =
            pending_art.iter().filter_map(|pending| Some((pending.job, pending.error.clone()?))).collect();
        errors.dedup_by_key(|(job, _)| *job);
        // What draws: the model line when known, else the backend's name.
        let backend = cx
            .try_global::<ArtBackendInfo>()
            .map(|info| info.model_line.clone())
            .or_else(|| cx.try_global::<ArtBackendName>().map(|name| name.0.clone()))
            .unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .px_1()
            .child(section_header("Art versions", cx))
            .child(self.render_art_style_menus(cx))
            .child(self.art_row("generate-art-1", "Generate art", CardCommand::GenerateArt, cx))
            .child(self.reference_row(cx))
            .child(
                div()
                    .px_2()
                    .pb_1()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .child(format!("with {backend}")),
            )
            .children(errors.into_iter().map(|(_, error)| {
                div()
                    .id(error.clone())
                    .mx_2()
                    .mb_1()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.error)
                    .child(error)
                    .test_support()
            }))
            .when(self.art_versions.is_empty() && pending_art.is_empty(), |el| {
                el.child(
                    div()
                        .px_2()
                        .pb_1()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_placeholder)
                        .child("No art yet"),
                )
            })
            .child(div().flex().flex_row().flex_wrap().gap(pt(2.)).px_1().children(thumbs).children(pending))
            .children(confirm)
            .child(
                div()
                    .id("add-art-version")
                    .flex()
                    .items_center()
                    .h(pt(24.))
                    .mt_1()
                    .px_2()
                    .rounded(pt(4.))
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(colors.text_muted)
                    .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
                    .cursor_pointer()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(CardCommand::AddArtVersion)))
                    .child("+ Add version"),
            )
    }
}
