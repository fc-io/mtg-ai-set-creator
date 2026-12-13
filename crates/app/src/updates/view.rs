//! What the user sees of updates: the status bar's item and Help ▸
//! Check for Updates….

use std::path::Path;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;

use super::{Status, Updates};
use crate::theme;

/// The status bar's update item, while there is one: "Update ready" (a
/// click offers to restart into it), "Update available" (a click
/// downloads it), the download, or in a copy that doesn't update itself
/// "vX.Y.Z is available" (a click offers its installer and notes).
pub fn status_item(root: &Path, cx: &App) -> Option<AnyElement> {
    let colors = theme::colors(cx);
    let ok: Hsla = rgb(0xa1c181).into();
    let (label, color, tip) = match super::status(cx) {
        Status::Ready(version) => (
            format!("Update ready: v{version} · installs on restart"),
            ok,
            "Installs when you quit. Click to restart into it now (your tabs are saved first)".to_string(),
        ),
        Status::Available(version) => (
            format!("Update available: v{version}"),
            colors.text,
            "Click to download it; it installs when you quit".to_string(),
        ),
        Status::Out(version) => {
            (format!("v{version} is available"), colors.text, super::notice_view::tip().to_string())
        }
        Status::Downloading(version) => {
            (format!("Downloading v{version}…"), colors.text_muted, "Downloading the update".to_string())
        }
        _ => return None,
    };
    let root = root.to_path_buf();
    Some(
        div()
            .id("update-status")
            .px_1p5()
            .rounded(px(4.))
            .flex_none()
            .whitespace_nowrap()
            .text_color(color)
            .hover(|el| el.bg(colors.ghost_element_hover))
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(move |_, window, cx| clicked(&root, window, cx))
            .child(label)
            .into_any_element(),
    )
}

fn clicked(root: &Path, window: &mut Window, cx: &mut App) {
    match super::status(cx) {
        Status::Ready(version) => {
            let answer = window.prompt(
                PromptLevel::Info,
                &format!("Restart to install v{version}?"),
                Some("Your tabs are saved first, and the app reopens this set. Or keep working: it installs when you quit."),
                &["Restart Now", "Later"],
                cx,
            );
            let root = root.to_path_buf();
            cx.spawn(async move |cx| {
                if answer.await.ok() == Some(0) {
                    cx.update(|cx| super::restart_now(&root, cx));
                }
            })
            .detach();
        }
        Status::Available(_) => download_found(cx),
        Status::Out(_) => super::notice_view::show(window, cx),
        _ => {}
    }
}

/// Downloads the update the last check found (installing automatically
/// is off, so it waited for a click).
fn download_found(cx: &mut App) {
    let (Ok(source), Some(found)) = (super::gate(), cx.global::<Updates>().found.clone()) else { return };
    cx.spawn(async move |cx| {
        super::download(source, found, cx).await;
    })
    .detach();
}

/// Help ▸ Check for Updates…: looks now and says what it found.
pub(super) fn check_by_hand(cx: &mut App) {
    match super::mode() {
        Err(off) => return tell("Updates are off", off.describe().to_string(), cx),
        Ok(super::Mode::Notify(source, copy)) => return super::notice_view::check_by_hand(source, copy, cx),
        Ok(super::Mode::Install(_)) => {}
    }
    cx.spawn(async move |cx| {
        let status = match super::status_of(cx) {
            Status::Ready(version) => Status::Ready(version),
            Status::Downloading(version) => Status::Downloading(version),
            _ => {
                // A failed or finished check may look again.
                cx.update(|cx| super::set_status(Status::Idle, cx));
                super::check(cx).await
            }
        };
        let current = env!("CARGO_PKG_VERSION");
        let (title, detail) = match status {
            Status::UpToDate | Status::Idle => {
                ("You're up to date".into(), format!("Version {current} is the newest."))
            }
            Status::Ready(version) => (
                format!("Version {version} is ready"),
                "It installs when you quit; or click “Update ready” in the status bar to restart now.".into(),
            ),
            Status::Downloading(version) => {
                (format!("Downloading version {version}"), "It installs when you quit.".into())
            }
            Status::Available(version) => (
                format!("Version {version} is out"),
                "Click “Update available” in the status bar to download it.".into(),
            ),
            Status::Checking => ("Still checking".into(), "Try again in a moment.".into()),
            Status::Out(version) => (format!("Version {version} is out"), String::new()),
            Status::Failed(err) => ("Couldn't check for updates".into(), err),
        };
        cx.update(|cx| tell(&title, detail, cx));
    })
    .detach();
}

/// A message in the active window.
pub(super) fn tell(title: &str, detail: String, cx: &mut App) {
    let Some(window) = cx.active_window().or_else(|| cx.windows().first().copied()) else { return };
    let title = title.to_string();
    window.update(cx, |_, window, cx| drop(window.prompt(PromptLevel::Info, &title, Some(&detail), &["OK"], cx))).ok();
}
