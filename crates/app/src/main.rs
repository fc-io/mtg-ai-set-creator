//! Card Set Creator (with AI integration): opens the set project given as the first argument,
//! else the set used last ([`recent`]), else the sample set (the app's copy,
//! made from `examples/sample-set` in a checkout: [`repo_sample`]), in a
//! Zed-style window (see [`workspace`]).
//!
//! Subcommands work without the window:
//! `mtg-ai-set-creator export-cockatrice <set-dir> [out.xml]` writes a
//! Cockatrice card database, `mtg-ai-set-creator render <set-dir>` the
//! card images (and the database pointing at them), `mtg-ai-set-creator
//! print <set-dir> [<file>]` a booster file's or print run's PDF
//! ([`print_cli`]), `mtg-ai-set-creator runs <set-dir> …` and `boosters
//! <set-dir> …` print runs and booster files ([`runs_cli`]),
//! `mtg-ai-set-creator generate-art <set-dir> <card.toml> [n]` new versions
//! of a card's art, `generate-art <set-dir> --missing` art for every card
//! without any and `generate-art <set-dir> --all --style <id>` every card's
//! art in a style ([`art_cli`]), `mtg-ai-set-creator update [--check]` an
//! update without the window ([`updates::cli`]), `mtg-ai-set-creator init <dir> [--name <name>] [--code <code>]` a new
//! set project with the default card template in `<dir>/template/`,
//! `mtg-ai-set-creator agent-eval` the agent's eval suite ([`agent_eval`]).
//!
//! On Windows the release build is a GUI program, so no console window
//! opens with it; the Windows zip's `mtg-ai-set-creator-cli.exe` is a small
//! console program that runs it for the subcommands, which attach to its
//! console ([`console`], `crates/cli_launcher`, `docs/production-builds.md`).

// Debug builds keep the console, for the log.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod about_dialog;
mod agent;
mod agent_eval;
mod ai_gate;
mod ai_prompts;
mod app_icon;
mod archive_view;
mod art;
mod art_cli;
mod art_progress;
mod art_style_creator;
mod art_styles_view;
mod attribution;
mod build_info;
mod card_image;
mod card_list;
mod card_names;
mod card_tab;
mod cards_view;
mod cli_args;
mod cli_process;
mod commands;
mod compare_view;
mod console;
mod constructed_view;
mod deck_import;
mod deck_sections;
mod deck_view;
mod draft_view;
mod dropdown;
mod filter_bar;
mod filters;
mod find_bin;
mod game_llm;
mod game_view;
mod git_notice;
mod github;
mod goals_view;
mod history_timeline;
mod icons;
mod issues_view;
mod keys;
mod keywords_view;
mod licenses_view;
mod lint_freshness;
mod live_image;
mod magic_set;
mod menu_bar;
mod menus;
mod mse_cli;
mod mse_dialog;
mod news_view;
mod palette;
mod photo_dialog;
mod play_library;
mod print_cli;
mod print_page;
mod project;
mod recent;
mod render;
mod repo_sample;
mod reveal;
mod runs_cli;
mod sample_dialog;
#[cfg(feature = "screenshot")]
mod screenshot;
mod selectable;
mod set_cards;
mod set_dialog;
mod set_lock;
mod set_overview;
mod set_progress;
mod set_switcher;
mod set_toml_view;
mod settings;
mod settings_view;
mod setup;
mod shared_pool;
mod shortcuts;
mod shown_cards;
#[cfg(test)]
mod spelling_tests;
mod symbol_preview;
mod symbol_view;
mod textarea_keys;
mod theme;
mod ui;
mod updates;
mod workspace;
mod zoom;

use gpui_kit::*;
use std::path::PathBuf;

use crate::workspace::{Quit, Workspace};

/// The app's name (docs/production-builds.md, "The app's name"). What a
/// build shows is [`build_info::BuildInfo::full_name`], with "Dev" or
/// "Beta" in it for those builds.
pub const APP_NAME: &str = "Card Set Creator (with AI integration)";
/// The app's name where the full one doesn't fit (the `.app`, the menu
/// bar, the Dock); a build shows [`build_info::BuildInfo::display_name`].
pub const SHORT_APP_NAME: &str = "Card Set Creator";

/// Kills every CLI still running (the agent's, the bots', the art's) as
/// the app quits, whichever windows are open, and starts no more
/// ([`cli_process::quit`]): quitting doesn't drop their tasks, which go
/// on until the app exits, and closing the last window releases its views,
/// and their own quit hooks with them, before the app quits. The one hook
/// for it, also with only Play Mode's window open.
fn kill_clis_on_quit(cx: &mut App) {
    cx.on_app_quit(|_| {
        cli_process::quit();
        // What those CLIs read a reference photo from.
        art::photo::remove_files();
        async {}
    })
    .detach();
}

/// The project to open: the first argument, else the set used last
/// (still there), else the sample set: in a checkout, its
/// `examples/sample-set`, which the window opens as the app's copy (made
/// from it the first time, [`repo_sample`]); else the app's copy
/// downloaded before (`docs/sample-set.md`); else a new set,
/// `~/Documents/MTG Sets/My Set`. Always an absolute path: an app started
/// from Finder runs in `/`, where a relative folder isn't there (and the
/// agent's CLI couldn't start in it).
fn project_root() -> PathBuf {
    let reopen = settings::get_bool(settings::Key::ReopenLast);
    let last = || reopen.then(|| recent::RecentSets::load().last_existing().map(|set| set.path.clone())).flatten();
    let root = std::env::args_os().nth(1).map(PathBuf::from).or_else(last).unwrap_or_else(|| {
        // A developer's checkout; else the copy File ▸ Open Sample Set downloaded.
        let sample = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
        let downloaded = || sync::sample::local_copy(&project::sets_dir());
        if sample.join(card::project::SET_FILE).is_file() {
            sample
        } else {
            downloaded().unwrap_or_else(|| project::sets_dir().join("My Set"))
        }
    });
    let root = std::path::absolute(&root).unwrap_or(root);
    // A new set starts with its card folder (and no print run until
    // Print… asks for one); not a checkout's sample, which the window
    // opens a copy of ([`repo_sample`]).
    if sync::sample::checkout::sample_of(&root).is_none() {
        card::links::create_dir_all(&card::folders::cards_dir(&root)).ok();
    }
    card::platform::canonical_or_same(&root)
}

/// Runs a subcommand, if the arguments name one, and returns whether it did.
/// The set a subcommand writes in is the folder it names, whatever its
/// `set.toml` is: each registers the path it uses (`cli_args::set_dir`).
fn run_subcommand() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !console::is_subcommand(args.first().map(String::as_str)) {
        return false;
    }
    let usage = format!(
        "usage: mtg-ai-set-creator [{} | {}",
        "<set-dir> | --version | init <dir> [--name <name>] [--code <code>] | export-cockatrice <set-dir> [out.xml] | render <set-dir>",
        print_cli::USAGE
    ) + &format!(
        " | {} | {} | {} | {} | {} | {} | {}]",
        updates::cli::USAGE,
        runs_cli::RUNS_USAGE,
        runs_cli::BOOSTERS_USAGE,
        art_cli::USAGE,
        mse_cli::IMPORT_USAGE,
        mse_cli::EXPORT_USAGE,
        agent_eval::USAGE
    );
    match args.first().map(String::as_str) {
        Some("init") => {
            let Some(dir) = args.get(1) else {
                eprintln!("{usage}");
                std::process::exit(2);
            };
            let mut flags = cli_args::Args::new(&args[2..]);
            let (name, code) = match (flags.value("--name"), flags.value("--code"), flags.positional()) {
                (Ok(name), Ok(code), Ok(rest)) if rest.is_empty() => (name, code),
                _ => {
                    eprintln!("{usage}");
                    std::process::exit(2);
                }
            };
            let root = cli_args::set_dir(dir);
            set_lock::warn_if_open(&root);
            match project::init(&root, name.as_deref(), code.as_deref()) {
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
            match card::cockatrice::export(&cli_args::set_dir(root), out.as_deref()) {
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
            match render::render_set(&cli_args::set_dir(root), card_image::store::disk_dir().as_deref()) {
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
        Some("runs") => {
            runs_cli::run(card::print_run::Folder::Runs, &args[1..]);
            true
        }
        Some("boosters") => {
            runs_cli::run(card::print_run::Folder::Boosters, &args[1..]);
            true
        }
        Some("generate-art") => {
            art_cli::run(&args[1..]);
            true
        }
        Some("import-mse") => {
            mse_cli::run_import(&args[1..]);
            true
        }
        Some("export-mse") => {
            mse_cli::run_export(&args[1..]);
            true
        }
        Some("agent-eval") => {
            agent_eval::run_cli(&args[1..]);
            true
        }
        Some("mcp") => {
            agent::tools::server::run_cli(&args[1..]);
            true
        }
        Some("update") => {
            updates::cli::run(&args[1..]);
            true
        }
        Some("-V" | "--version") => {
            println!("{}", build_info::current().line(&updates::describe_gate()));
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
    // Velopack's install, update and uninstall hooks: first, before
    // anything else runs (they may exit the process).
    updates::startup_hook();
    #[cfg(windows)]
    if console::is_subcommand(std::env::args().nth(1).as_deref()) {
        console::attach();
    }
    // The links out of a set allowed on this computer (`card::links`).
    settings::links::apply();
    if let Some(file) = settings::settings_file()
        && let Some(parent) = file.parent()
    {
        card::magic_set::managed::use_registry(parent.join("magic-originals"));
    }
    if run_subcommand() {
        return;
    }
    setup::note_launch();
    let model_note = settings::migrate_image_model();
    // Whether there's a git to run, asked beside the start so that the
    // window's first git command finds the answer (`card::git_check`).
    std::thread::spawn(card::git_check::installed);
    // The window's thread: a file another program holds is waited for a
    // moment only here, then read again off it (`card::platform`).
    card::platform::mark_ui_thread();
    let root = project_root();
    gpui_kit::application().with_assets(icons::Assets).run(move |cx| {
        gpui_kit::init(cx);
        app_icon::set();
        theme::init(cx);
        live_image::init(cx);
        settings::watch::init(cx);
        zoom::init(cx);
        github::account::refresh(cx);
        // A set opened from GitHub (a partial clone) fetches old versions
        // with the account's token.
        card::history::set_fetch_env(|| {
            github::account::token().map(|token| sync::git::Auth::new(token).env()).unwrap_or_default()
        });
        // Choices made on the Resolve page still count after a restart:
        // what the app wrote is kept beside its settings.
        sync::conflict::set_choices_dir(|| {
            settings::settings_file().and_then(|file| Some(file.parent()?.join("merge-choices")))
        });
        setup::refresh(cx);
        card_image::init(cx);
        card_tab::overlay::init(cx);
        updates::init(cx);
        workspace::bind_keys(cx);
        cx.on_action(|_: &Quit, cx| cx.quit());
        kill_clis_on_quit(cx);
        std::thread::spawn(|| art::photo::sweep(&std::env::temp_dir()));
        workspace::init_window_menu(cx);
        menus::refresh(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let (_window, workspace) = open_set_window(root, cx).expect("failed to open the window");
        if let Some(note) = model_note {
            workspace.update(cx, |workspace, cx| workspace.say(note, cx));
        }
        #[cfg(feature = "screenshot")]
        screenshot::run_script(_window, workspace, cx);
        cx.activate(true);
    });
}

/// Opens a window on the set at `root` (File ▸ Open Recent with ⌘, the
/// switcher's ⌘Enter, and the first window at launch).
pub fn open_set_window(root: PathBuf, cx: &mut App) -> anyhow::Result<(AnyWindowHandle, Entity<Workspace>)> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(size(px(1440.), px(900.)), cx)),
        titlebar: Some(TitlebarOptions {
            title: Some(build_info::current().full_name().into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(10.), px(10.))),
        }),
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| Workspace::new(root, agent::choose_backend(), window, cx))
    })
}
