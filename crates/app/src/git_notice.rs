//! Telling the person when this computer has no git the app can use
//! (`card::git_check`), and helping them get one. The app looks once, off
//! the UI thread, as its first window opens ([`start`]); while there is a
//! problem it looks again on Check Again and when a window of it comes to
//! the front ([`look_if_wrong`]), so nothing needs a restart. Every
//! workspace follows ([`crate::workspace`]'s `git.rs`): its history starts
//! by itself once git is there.
//!
//! The notice ([`banner`]) shows below the panes, as the workspace's other
//! banners do, from the first start until git works or it is put away,
//! which holds for that problem alone ([`card::git_check::Git::problem`]),
//! kept beside the recent sets. What needs git (the history's pages,
//! sharing) shows the same help in its place ([`help`]), put away or not.
//!
//! Nothing here installs anything by itself: macOS's button runs Apple's
//! own installer when it is clicked, Windows' opens Git for Windows' page,
//! and Linux gets its distro's command to copy.

use std::path::PathBuf;

use card::git_check::{self, Act, Git, Platform};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme;
use crate::zoom::pt;

const FILE: &str = "git-notice.txt";
const WARN: u32 = 0xdec184;

/// What the app knows of the computer's git.
#[derive(Default)]
pub struct GitWatch {
    git: Option<Git>,
    platform: Option<Platform>,
    looking: bool,
    /// Check Again was pressed, and it was the same as before.
    still: bool,
    /// The problem whose notice was put away.
    put_away: Option<String>,
    /// What became of a click on the help: its command copied, Apple's
    /// installer opened (or not).
    did: Option<SharedString>,
}

impl Global for GitWatch {}

/// Beside the recent sets, which tests don't have.
fn file() -> Option<PathBuf> {
    Some(crate::recent::file()?.with_file_name(FILE))
}

/// The computer's git, once looked at.
pub fn known(cx: &App) -> Option<&Git> {
    cx.try_global::<GitWatch>()?.git.as_ref()
}

/// The git that can't keep a history, if that is so.
pub fn no_history(cx: &App) -> Option<&Git> {
    known(cx).filter(|git| !git.has_history())
}

/// The git that can't share, if that is so.
pub fn no_sharing(cx: &App) -> Option<&Git> {
    known(cx).filter(|git| !git.can_share())
}

/// Looks for the first time, unless that is done.
pub fn start(cx: &mut App) {
    if cx.try_global::<GitWatch>().is_some() {
        return;
    }
    let put_away = file().and_then(|file| std::fs::read_to_string(file).ok()).map(|text| text.trim().to_owned());
    cx.set_global(GitWatch { put_away, ..Default::default() });
    look(false, cx);
}

/// A window came to the front: looks again where something was wrong.
pub fn look_if_wrong(cx: &mut App) {
    if no_sharing(cx).is_some() {
        look(false, cx);
    }
}

/// Looks at the computer's git, off the UI thread; `asked` by Check Again.
fn look(asked: bool, cx: &mut App) {
    let watch = cx.default_global::<GitWatch>();
    if watch.looking {
        return;
    }
    watch.looking = true;
    if asked {
        (watch.still, watch.did) = (false, None);
        cx.refresh_windows();
    }
    let task = cx.background_spawn(async move { (git_check::check(), Platform::this()) });
    cx.spawn(async move |cx| {
        let (git, platform) = task.await;
        cx.update(|cx| found(git, platform, asked, cx));
    })
    .detach();
}

fn found(git: Git, platform: Platform, asked: bool, cx: &mut App) {
    let watch = cx.default_global::<GitWatch>();
    let before = watch.git.replace(git.clone());
    let same = before.as_ref() == Some(&git);
    watch.looking = false;
    watch.platform = Some(platform);
    watch.still = asked && same;
    if !same {
        watch.did = None;
    }
    let solved = git.problem().is_none() && watch.put_away.take().is_some();
    if solved && let Some(file) = file() {
        // Should it come back, it is said again.
        std::fs::remove_file(file).ok();
    }
    // Nothing on screen says anything of a git that was always fine.
    if asked || (!same && !(before.is_none() && git.can_share())) {
        cx.refresh_windows();
    }
}

/// Not Now: the notice goes for this problem; another shows again.
fn put_away(cx: &mut App) {
    let Some(problem) = known(cx).and_then(Git::problem) else { return };
    if let Some(file) = file()
        && let Err(err) = card::project::atomic_write(&file, &format!("{problem}\n"))
    {
        eprintln!("mtg-ai-set-creator: can't write {}: {err}", file.display());
    }
    cx.default_global::<GitWatch>().put_away = Some(problem);
    cx.refresh_windows();
}

#[cfg(test)]
thread_local! {
    static ACTS: std::cell::RefCell<Vec<Act>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// What was clicked on this thread, for tests: nothing is opened there.
#[cfg(all(test, unix))]
pub fn acts() -> Vec<Act> {
    ACTS.with(|acts| acts.borrow().clone())
}

fn act(act: Act, cx: &mut App) {
    #[cfg(test)]
    ACTS.with(|acts| acts.borrow_mut().push(act));
    match act {
        Act::Open { url, .. } => cx.open_url(url),
        Act::AppleInstaller => {
            // Its window is macOS's; coming back from it looks again.
            let task = cx.background_spawn(async move { git_check::open_apple_installer() });
            cx.spawn(async move |cx| {
                let did = match task.await {
                    Ok(()) => "Follow Apple's installer, then come back here".to_owned(),
                    Err(err) => format!("{err:#}"),
                };
                cx.update(|cx| {
                    cx.default_global::<GitWatch>().did = Some(did.into());
                    cx.refresh_windows();
                });
            })
            .detach();
        }
    }
}

/// How to get a git that works on this computer: a button or a command to
/// copy, and Check Again. `id` tells one place's from another's.
fn steps(id: &'static str, git: &Git, cx: &App) -> Div {
    let colors = theme::colors(cx);
    let watch = cx.try_global::<GitWatch>();
    let platform = watch.and_then(|watch| watch.platform.clone()).unwrap_or_else(Platform::this);
    let help = git.help(&platform);
    let (looking, still) = watch.map_or((false, false), |watch| (watch.looking, watch.still));
    let did = watch.and_then(|watch| watch.did.clone());
    let named = |what: &str| SharedString::from(format!("{id}-{what}"));
    let told = did.or_else(|| still.then(|| "Checked just now: it's still the same".into()));
    div().flex().flex_col().gap_1p5().child(div().text_color(colors.text).child(help.say)).child(
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .when_some(help.act, |el, what| {
                el.child(
                    Button::new(named("act"))
                        .label(what.label())
                        .primary()
                        .small()
                        .on_click(move |_, _, cx| act(what, cx)),
                )
            })
            .when_some(help.command, |el, command| {
                let copied = command.clone();
                el.child(
                    div()
                        // Wraps where there is little room (the dialog).
                        .min_w_0()
                        .max_w_full()
                        .px_2()
                        .py(pt(3.))
                        .rounded(pt(4.))
                        .bg(colors.editor_background)
                        .border_1()
                        .border_color(colors.border_variant)
                        .font_family(theme::BUFFER_FONT_FAMILY)
                        .text_color(colors.text)
                        .child(command),
                )
                .child(Button::new(named("copy")).label("Copy Command").small().on_click(
                    move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                        cx.default_global::<GitWatch>().did = Some("Copied: paste it in a terminal".into());
                        cx.refresh_windows();
                    },
                ))
            })
            .child(
                Button::new(named("check"))
                    .label(if looking { "Checking…" } else { "Check Again" })
                    .small()
                    .disabled(looking)
                    .on_click(|_, _, cx| look(true, cx)),
            )
            .children(told.map(|told| div().text_color(colors.text_muted).child(told))),
    )
}

/// What is wrong with `git` and how to fix it, in place of what needs it.
pub fn help(id: &'static str, git: &Git, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id(id)
        .debug_selector(move || id.into())
        .flex()
        .flex_col()
        .gap_2()
        .text_size(theme::TEXT_UI_SM_SIZE)
        .child(div().text_size(theme::TEXT_UI_SIZE).text_color(rgb(WARN)).child(git.headline()))
        .child(div().text_color(colors.text_muted).child(git.lost()))
        .child(steps(id, git, cx))
}

/// The notice below the panes, while there is a problem that wasn't put
/// away.
pub fn banner(cx: &App) -> Option<AnyElement> {
    let watch = cx.try_global::<GitWatch>()?;
    let git = watch.git.as_ref()?;
    let problem = git.problem()?;
    if watch.put_away.as_ref() == Some(&problem) {
        return None;
    }
    let colors = theme::colors(cx);
    Some(
        div()
            .id("git-banner")
            .debug_selector(|| "git-banner".into())
            .flex()
            .flex_row()
            .items_start()
            .gap_2()
            .flex_none()
            .px_3()
            .py_2()
            .bg(colors.panel_background)
            .border_t_1()
            .border_color(colors.border)
            .child(div().flex_1().min_w_0().child(help("git-notice", git, cx)))
            .child(Button::new("git-notice-not-now").label("Not Now").ghost().small().on_click(|_, _, cx| put_away(cx)))
            .into_any_element(),
    )
}
