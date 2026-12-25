//! The open set's links that lead out of its folder and aren't allowed on
//! this computer ([`card::links`]): looked for off the UI thread when the
//! set opens and when the watcher sees a link made, removed or pointed
//! elsewhere, and shown in a banner below the panes, one row per link with
//! where it really leads and an Allow button of its own. Nothing is
//! allowed until the person says so, link by link; until then nothing is
//! saved through one, and nothing behind one is sent (the agent, an art
//! request) or copied (into the set, an export), each saying why
//! (`card::links::check`, `card::links::may_take`). Allowing keeps
//! the link in the app's settings ([`crate::settings::links`]), never in
//! the set. Not Now puts the banner away until the set is opened again, a
//! write through one of its links is refused, or a link it didn't list
//! comes; the links stay refused. The banner lists every link out of the
//! set not allowed now: those its look over the set found, and those a
//! write was refused through (one the look didn't reach too), filtered as
//! it is drawn, so a link whose allowance was taken out of the settings
//! shows again.

use std::collections::{HashMap, HashSet};

use card::links::OutsideLink;
use gpui_kit::Global;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::prelude::FluentBuilder as _;

use super::*;
use crate::theme;

/// How many links the bar lists; then how many more.
const BAR_ROWS: usize = 10;

/// Each open set's links out of it, as its last look found them, by its
/// folder, and the sets whose banner was put away: the number of the last
/// write refused in it then ([`card::links::refused_in`]), and the links
/// the banner listed.
#[derive(Default)]
struct SetLinks {
    shown: HashMap<PathBuf, Vec<OutsideLink>>,
    hidden: HashMap<PathBuf, (u64, Vec<card::links::Allowed>)>,
}

impl Global for SetLinks {}

impl Workspace {
    /// The set opened: its banner shows again, if it was put away, and its
    /// links are looked for.
    pub(super) fn links_opened(&mut self, cx: &mut Context<Self>) {
        let root = self.root(cx);
        // The set's folder is the one opened, whatever its set.toml is.
        card::links::opened(&root);
        cx.default_global::<SetLinks>().hidden.remove(&root);
        self.scan_links(cx);
    }

    /// Not Now: the banner goes until the set opens again or a write
    /// through one of its links is refused.
    pub(super) fn put_links_away(&mut self, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let listed = self.outside_links_shown(cx).into_iter().map(|link| link.key).collect();
        let last = card::links::refused_in(&root).0;
        cx.default_global::<SetLinks>().hidden.insert(root, (last, listed));
        cx.notify();
    }

    /// Looks for the set's links out of its folder, off the UI thread, and
    /// shows those not allowed here.
    pub(super) fn scan_links(&mut self, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let task = cx.background_spawn({
            let root = root.clone();
            async move { card::links::outside_links(&root) }
        });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            this.update(cx, |this, cx| {
                if this.root(cx) != root {
                    return;
                }
                cx.default_global::<SetLinks>().shown.insert(root, found);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The watcher saw `paths` change: where one is a link now, or is gone
    /// (it may have been one), what was found there is forgotten, and the
    /// set looked at again when a link came, went or changed.
    pub(super) fn links_changed(&mut self, paths: &HashSet<PathBuf>, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let listed: Vec<PathBuf> = cx
            .try_global::<SetLinks>()
            .and_then(|links| links.shown.get(&root))
            .map(|links| links.iter().map(|link| link.root.join(&link.key.link)).collect())
            .unwrap_or_default();
        // A look over the whole folder (the watcher lost track, or the
        // set's folder itself changed): everything is looked at again.
        if paths.contains(&root) {
            card::links::forget(&root);
            self.scan_links(cx);
            return;
        }
        let mut again = false;
        for path in paths {
            let link = path.symlink_metadata().map(|meta| meta.is_symlink());
            if link.as_ref().map_or(true, |link| *link) {
                card::links::forget(path);
            }
            again |= matches!(link, Ok(true)) || listed.contains(path);
        }
        if again {
            self.scan_links(cx);
        }
    }

    /// The links the banner lists: out of the open set and not allowed
    /// now, those its look found and those a write was refused through.
    pub(super) fn outside_links_shown(&self, cx: &App) -> Vec<OutsideLink> {
        let root = self.root(cx);
        let mut links: Vec<OutsideLink> =
            cx.try_global::<SetLinks>().and_then(|links| links.shown.get(&root).cloned()).unwrap_or_default();
        for refused in card::links::refused_in(&root).1 {
            if !links.iter().any(|link| link.key == refused.key) {
                links.push(refused);
            }
        }
        links.retain(|link| !link.is_allowed());
        links
    }

    /// Allow: the banner's link `ix`, kept in the settings, in effect at
    /// once.
    pub(super) fn allow_link(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(link) = self.outside_links_shown(cx).get(ix).cloned() else { return };
        let name = card::links::shown(&link.key.link);
        match crate::settings::links::allow(&link.key) {
            Ok(crate::settings::links::Kept::Settings) => {
                self.notice = Some(format!("“{name}” is allowed on this computer").into());
            }
            Ok(crate::settings::links::Kept::Session) => {
                self.notice = Some(
                    format!(
                        "“{name}” is allowed until the app quits: its path isn't text the settings can keep, so \
                         it will be asked about again"
                    )
                    .into(),
                );
            }
            Err(err) => self.notice = Some(format!("Couldn't allow “{name}”: {err:#}").into()),
        }
        cx.notify();
    }

    /// Below the panes while the open set has links out of it that aren't
    /// allowed: each named, with where it leads and Allow.
    pub(super) fn render_links_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let root = self.root(cx);
        let links = self.outside_links_shown(cx);
        if links.is_empty() {
            return None;
        }
        // Put away: until a write is refused in the set or a link comes
        // that it didn't list.
        let last = card::links::refused_in(&root).0;
        let hidden = cx.try_global::<SetLinks>().and_then(|links| links.hidden.get(&root));
        if hidden.is_some_and(|(at, listed)| *at == last && links.iter().all(|link| listed.contains(&link.key))) {
            return None;
        }
        let colors = theme::colors(cx);
        let headline = match links.len() {
            1 => "This set has a link that leads out of its folder. Until you allow it on this computer, the app \
                  won't save into the folder it leads to, nor send or copy what's in it (to the agent, an art \
                  request, an export or into the set). Drawing what's there on cards goes on as before."
                .to_string(),
            n => format!(
                "This set has {n} links that lead out of its folder. Until you allow one on this computer, the app \
                 won't save into the folder it leads to, nor send or copy what's in it (to the agent, an art \
                 request, an export or into the set). Drawing what's there on cards goes on as before."
            ),
        };
        // At most [`BAR_ROWS`], then how many more: a set's author picks how
        // many links it has.
        let more = links.len().saturating_sub(BAR_ROWS);
        let rows = links.into_iter().take(BAR_ROWS).enumerate().map(|(ix, link)| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(div().flex_1().min_w_0().text_color(colors.text).child(link.row()))
                .child(
                    Button::new(("links-allow", ix))
                        .label("Allow")
                        .small()
                        .on_click(cx.listener(move |this, _, _, cx| this.allow_link(ix, cx))),
                )
        });
        Some(
            div()
                .id("links-banner")
                .debug_selector(|| "links-banner".into())
                .flex()
                .flex_col()
                .gap_1()
                .flex_none()
                .px_2()
                .py_1()
                .bg(colors.panel_background)
                .border_t_1()
                .border_color(colors.border)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().min_w_0().text_color(colors.text).child(headline))
                        .child(
                            Button::new("links-not-now")
                                .label("Not Now")
                                .ghost()
                                .small()
                                .on_click(cx.listener(|this, _, _, cx| this.put_links_away(cx))),
                        ),
                )
                .children(rows)
                .when(more > 0, |bar| {
                    bar.child(
                        div()
                            .text_color(colors.text_muted)
                            .child(format!("and {more} more: each shows here once one above is allowed or gone")),
                    )
                })
                .into_any_element(),
        )
    }
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod tests;
