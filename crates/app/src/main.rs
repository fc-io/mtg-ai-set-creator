//! MTG AI Set Creator: opens the set project given as the first argument,
//! or the sample set in `examples/sample-set`, in a Zed-style window (see
//! [`workspace`]).
//!
//! Subcommands work without the window:
//! `mtg-ai-set-creator export-cockatrice <set-dir> [out.xml]` writes a
//! Cockatrice card database, `mtg-ai-set-creator render <set-dir>` the
//! card images (and the database pointing at them), `mtg-ai-set-creator
//! print <set-dir>` the print PDF in pick order ([`print_cli`]),
//! `mtg-ai-set-creator generate-art <set-dir> <card.toml> [n]` new versions
//! of a card's art ([`art_cli`]), `mtg-ai-set-creator init <dir> [--name <name>] [--code <code>]` a new
//! set project with the default card template in `<dir>/template/`.

mod agent;
mod art;
mod art_cli;
mod card_image;
mod card_tab;
mod live_image;
mod pickorder_cli;
mod print_cli;
mod project;
mod render;
mod set_overview;
#[cfg(feature = "screenshot")]
mod screenshot;
mod theme;
mod workspace;

use std::path::PathBuf;
use gpui_kit::*;

use crate::workspace::{
    ActivateNextTab, ActivatePreviousTab, CloseActiveTab, EjectTemplate, ExportCardImages, ExportCockatrice, NewSet, OpenPickOrder, Print,
    FocusAgent, NewCard, OpenFolder, Quit, ResetZoom, ToggleCardSidebar, ZoomIn, ZoomOut, ToggleCardView, ToggleLeftDock, ToggleRightDock,
    Workspace,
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
    // A new set (no `cards/` yet) starts with its pick order.
    let new_set = !root.join(card::project::CARDS_DIR).exists();
    std::fs::create_dir_all(root.join(card::project::CARDS_DIR)).ok();
    if new_set {
        card::pickorder::create(&root).ok();
    }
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
                MenuItem::action("New Set…", NewSet),
                MenuItem::action("Open Set Folder…", OpenFolder),
                MenuItem::action("Copy Default Card Template into Set", EjectTemplate),
                MenuItem::separator(),
                MenuItem::action("Export to Cockatrice", ExportCockatrice),
                MenuItem::action("Export Card Images", ExportCardImages),
                MenuItem::separator(),
                MenuItem::action("Pick Order", OpenPickOrder),
                MenuItem::action("Print…", Print),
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
                MenuItem::action("Toggle Card Sidebar", ToggleCardSidebar),
                MenuItem::action("Zoom In", ZoomIn),
                MenuItem::action("Zoom Out", ZoomOut),
                MenuItem::action("Actual Size", ResetZoom),
                MenuItem::separator(),
                MenuItem::action("Next Tab", ActivateNextTab),
                MenuItem::action("Previous Tab", ActivatePreviousTab),
                MenuItem::action("Focus Agent", FocusAgent),
            ],
            disabled: false,
        },
    ]
}

/// Runs a subcommand, if the arguments name one, and returns whether it did.
fn run_subcommand() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = format!("usage: mtg-ai-set-creator [{} | {}", "<set-dir> | init <dir> [--name <name>] [--code <code>] | export-cockatrice <set-dir> [out.xml] | render <set-dir>", print_cli::USAGE) + &format!(" | {} | {}]", pickorder_cli::USAGE, art_cli::USAGE);
    match args.first().map(String::as_str) {
        Some("init") => {
            let Some(dir) = args.get(1) else {
                eprintln!("{usage}");
                std::process::exit(2);
            };
            let flag = |name: &str| {
                args.iter()
                    .position(|arg| arg == name)
                    .and_then(|i| args.get(i + 1))
                    .map(String::as_str)
            };
            match project::init(&PathBuf::from(dir), flag("--name"), flag("--code")) {
                Ok(made) => println!("{dir}: {} files and folders made", made.len()),
                Err(err) => {
                    eprintln!("init failed: {err:#}");
                    std::process::exit(1);
                }
            }
            true
        }
        Some("export-cockatrice") => {
            let Some(root) = args.get(1) else {
                eprintln!("{usage}");
                std::process::exit(2);
            };
            let out = args.get(2).map(PathBuf::from);
            match card::cockatrice::export(&PathBuf::from(root), out.as_deref()) {
                Ok((path, skipped)) => {
                    for (file, err) in skipped {
                        eprintln!("skipped {}: {err}", file.display());
                    }
                    println!("{}", path.display());
                }
                Err(err) => {
                    eprintln!("export failed: {err:#}");
                    std::process::exit(1);
                }
            }
            true
        }
        Some("render") => {
            let Some(root) = args.get(1) else {
                eprintln!("{usage}");
                std::process::exit(2);
            };
            match render::render_set(&PathBuf::from(root)) {
                Ok(images) => println!("{} card images", images.len()),
                Err(err) => {
                    eprintln!("render failed: {err:#}");
                    std::process::exit(1);
                }
            }
            true
        }
        Some("print") => {
            print_cli::run(&args[1..]);
            true
        }
        Some("pickorder") => {
            pickorder_cli::run(&args[1..]);
            true
        }
        Some("generate-art") => {
            art_cli::run(&args[1..]);
            true
        }
        Some("-h" | "--help" | "help") => {
            println!("{usage}");
            true
        }
        _ => false,
    }
}

fn main() {
    if run_subcommand() {
        return;
    }
    let root = project_root();
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        live_image::init(cx);
        card_image::init(cx);
        card_tab::overlay::init(cx);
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
            cx.new(|cx| Workspace::new(root, agent::choose_backend(), window, cx))
        })
        .expect("failed to open the window");
        #[cfg(feature = "screenshot")]
        screenshot::run_script(_window, _workspace, cx);
        cx.activate(true);
    });
}
