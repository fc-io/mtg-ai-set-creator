//! MTG AI Set Creator: opens the set project given as the first argument,
//! or the sample set in `examples/sample-set`, in a Zed-style window (see
//! [`workspace`]).

mod agent;
mod card_preview;
mod card_tab;
mod project;
#[cfg(feature = "screenshot")]
mod screenshot;
mod theme;
mod workspace;

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::*;

use crate::agent::stub::StubBackend;
use crate::workspace::{
    ActivateNextTab, ActivatePreviousTab, CloseActiveTab, FocusAgent, NewCard, OpenFolder, Quit,
    ToggleCardView, ToggleLeftDock, ToggleRightDock, Workspace,
};

const APP_NAME: &str = "MTG AI Set Creator";

/// The project to open: the first argument, or the sample set.
fn project_root() -> PathBuf {
    let root = std::env::args_os().nth(1).map(PathBuf::from).unwrap_or_else(|| {
        let sample = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
        if sample.exists() {
            sample
        } else {
            PathBuf::from("examples/sample-set")
        }
    });
    std::fs::create_dir_all(root.join(card::project::CARDS_DIR)).ok();
    root.canonicalize().unwrap_or(root)
}

fn menus() -> Vec<Menu> {
    vec![
        Menu {
            name: APP_NAME.into(),
            items: vec![MenuItem::action(format!("Quit {APP_NAME}"), Quit)],
            disabled: false,
        },
        Menu {
            name: "File".into(),
            items: vec![
                MenuItem::action("New Card", NewCard),
                MenuItem::action("Open Set Folder…", OpenFolder),
                MenuItem::separator(),
                MenuItem::action("Close Tab", CloseActiveTab),
            ],
            disabled: false,
        },
        Menu {
            name: "View".into(),
            items: vec![
                MenuItem::action("Toggle Project Panel", ToggleLeftDock),
                MenuItem::action("Toggle Agent Panel", ToggleRightDock),
                MenuItem::action("Toggle Preview / TOML", ToggleCardView),
                MenuItem::separator(),
                MenuItem::action("Next Tab", ActivateNextTab),
                MenuItem::action("Previous Tab", ActivatePreviousTab),
                MenuItem::action("Focus Agent", FocusAgent),
            ],
            disabled: false,
        },
    ]
}

fn main() {
    let root = project_root();
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        workspace::bind_keys(cx);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.set_menus(menus());
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(size(px(1440.), px(900.)), cx)),
            titlebar: Some(TitlebarOptions {
                title: Some(APP_NAME.into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(10.), px(10.))),
            }),
            ..Default::default()
        };
        let (_window, _workspace) = gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| Workspace::new(root, Arc::new(StubBackend), window, cx))
        })
        .expect("failed to open the window");
        #[cfg(feature = "screenshot")]
        screenshot::run_script(_window, _workspace, cx);
        cx.activate(true);
    });
}
