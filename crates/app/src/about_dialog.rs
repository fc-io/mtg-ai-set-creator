//! App ▸ About (Help ▸ About on Windows and Linux): the app's icon, name
//! and version, what the build is ([`crate::build_info`]) and whether it
//! updates itself, in a dialog over the window like the app's others.
//! Copy details copies the line `--version` prints, for bug reports;
//! Licenses opens the Open Source Licenses tab ([`crate::licenses_view`]).

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::*;

use crate::build_info::BuildInfo;
use crate::theme;

const REPO: &str = "https://github.com/fc-io/mtg-ai-set-creator";

static ICON: LazyLock<Arc<Image>> = LazyLock::new(|| {
    let png = include_bytes!("../../../resources/icon/icon-512.png");
    Arc::new(Image::from_bytes(ImageFormat::Png, png.to_vec()))
});

pub enum AboutEvent {
    Dismiss,
    OpenLicenses,
}

pub struct AboutDialog {
    info: BuildInfo,
    /// What [`crate::updates::describe`] said when About opened.
    updates: String,
    /// "Copied" shows on the button until this many copies' timer ends.
    copied: usize,
    focus: FocusHandle,
}

impl EventEmitter<AboutEvent> for AboutDialog {}

impl Focusable for AboutDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl AboutDialog {
    pub fn new(info: BuildInfo, updates: String, cx: &mut Context<Self>) -> Self {
        Self { info, updates, copied: 0, focus: cx.focus_handle() }
    }

    /// The label and value rows under the version.
    pub fn rows(&self) -> Vec<(&'static str, String)> {
        self.info.rows(&self.updates)
    }

    /// Copies the `--version` line, and says "Copied" for a moment.
    pub fn copy(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.info.line(&self.updates)));
        self.copied += 1;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1500)).await;
            this.update(cx, |this, cx| {
                this.copied -= 1;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if matches!(event.keystroke.key.as_str(), "escape" | "enter") {
            cx.stop_propagation();
            cx.emit(AboutEvent::Dismiss);
        }
    }

    fn link(id: &'static str, label: &'static str, url: &'static str) -> Button {
        Button::new(id).label(label).ghost().small().on_click(move |_, _, cx| cx.open_url(url))
    }
}

impl Render for AboutDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_4()
            .px_4()
            .pt_4()
            .pb_3()
            .child(img(ICON.clone()).flex_none().size(px(64.)).rounded(px(12.)))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(div().text_color(colors.text).font_weight(FontWeight::SEMIBOLD).child(self.info.full_name()))
                    .child(
                        div()
                            .text_size(px(24.))
                            .text_color(colors.text)
                            .child(format!("Version {}", self.info.version)),
                    ),
            )
            .child(
                div().self_start().child(
                    Button::new("about-x")
                        .label("×")
                        .ghost()
                        .xsmall()
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(AboutEvent::Dismiss))),
                ),
            );
        let rows = self.rows().into_iter().map(|(label, value)| {
            div()
                .flex()
                .flex_row()
                .gap_3()
                .child(div().w(px(72.)).flex_none().text_color(colors.text_muted).child(label))
                .child(div().flex_1().min_w_0().text_color(colors.text).child(value))
        });
        let list = div()
            .flex()
            .flex_col()
            .gap_1()
            .mx_4()
            .px_3()
            .py_2()
            .rounded(px(6.))
            .bg(colors.element_background)
            .border_1()
            .border_color(colors.border_variant)
            .text_size(theme::TEXT_UI_SM_SIZE)
            .children(rows);
        let footer = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_4()
            .py_3()
            .child(Self::link("about-github", "GitHub", REPO))
            .child(Self::link("about-docs", "Docs", crate::workspace::DOCS_URL))
            .child(
                Button::new("about-licenses")
                    .label("Licenses")
                    .ghost()
                    .small()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(AboutEvent::OpenLicenses))),
            )
            .child(div().flex_1())
            .child(
                Button::new("about-copy")
                    .label(if self.copied > 0 { "Copied" } else { "Copy details" })
                    .ghost()
                    .small()
                    .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
            )
            .child(
                Button::new("about-close")
                    .label("Close")
                    .small()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(AboutEvent::Dismiss))),
            );
        div()
            .id("about-dialog")
            .key_context("AboutDialog")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::on_key))
            .w(px(440.))
            .flex()
            .flex_col()
            .bg(colors.panel_background)
            .border_1()
            .border_color(colors.border)
            .rounded(px(8.))
            .shadow_lg()
            .overflow_hidden()
            .text_size(theme::TEXT_UI_SIZE)
            .child(header)
            .child(list)
            .child(footer)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, TestAppContext, VisualTestContext};

    use super::AboutDialog;
    use crate::build_info::BuildInfo;

    const INFO: BuildInfo = BuildInfo {
        version: "0.1.5",
        tag: "v0.1.5-beta.2",
        commit: "7cb67539",
        date: "2026-12-04",
        os: "macos",
        arch: "aarch64",
    };

    #[gpui_kit::test]
    fn about_shows_the_build_and_copies_the_version_line(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(cx);
        });
        let updates = "updates on, beta channel, from fc-io/mtg-ai-set-creator".to_string();
        let mut dialog = None;
        let window = cx.add_window(|window, cx| {
            let view = cx.new(|cx| AboutDialog::new(INFO, updates.clone(), cx));
            dialog = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        });
        let dialog = dialog.unwrap();
        let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
        cx.run_until_parked();

        let labels: Vec<_> = dialog.read_with(cx, |this, _| this.rows().into_iter().map(|(label, _)| label).collect());
        assert_eq!(labels, ["Release", "Commit", "Built", "Channel", "Platform", "Updates"]);
        let rows = dialog.read_with(cx, |this, _| this.rows());
        assert!(rows.contains(&("Release", "v0.1.5-beta.2".into())), "{rows:?}");
        assert!(rows.contains(&("Updates", updates.clone())), "{rows:?}");

        dialog.update(cx, |this, cx| this.copy(cx));
        cx.run_until_parked();
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied, Some(INFO.line(&updates)));
        assert!(dialog.read_with(cx, |this, _| this.copied > 0));
    }
}
