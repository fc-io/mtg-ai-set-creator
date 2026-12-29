//! Scripted screenshots for development, behind the `screenshot` feature.
//!
//! `MTG_SCREENSHOT_STEPS` is a comma-separated script run against the
//! main window. Positions are window-local points written `XxY`:
//!
//! - `wait:<ms>` pauses,
//! - `play` opens Play Mode as its own window's ⌘⇧D does: with the set it
//!   drafted in last, not the editor's (`key:cmd-shift-d` in the editor
//!   opens it on the editor's set),
//! - `play:<command>` drives Play Mode: `play:home`, `play:lobby`,
//!   `play:set=1` (the set picker's second set), `play:games`,
//!   `play:constructed`, `play:decks`, `play:closed`,
//! - `limited:<command>` opens Limited's workspace (`limited:open`) and
//!   drives it: `limited:add=SWE`, `limited:lobby=SWE`,
//!   `limited:pick-order=SWE`, `limited:split`
//!   (`crate::workspace::limited::script`),
//! - `simulator` targets the open Play Mode window; `editor` returns,
//! - `help` opens Help ▸ Keyboard Shortcuts from the window targeted, and
//!   `shortcuts` targets that page's window,
//! - `game:<command>` drives Play Mode's Games page: `game:open`,
//!   then `game:quick`, `game:bot`, `game:mid`, `game:key=d`… (see
//!   `crate::game_view::script`),
//! - `cgame:<command>` drives the constructed Games page (the Play
//!   library's) as `game:` drives the limited one: `cgame:open`,
//!   `cgame:bot` (two library decks, the Non-LLM bot second),
//!   `cgame:home`, `cgame:delete=0` (Delete on the first game listed,
//!   `cgame:delete=broken` on a file that doesn't read), `cgame:undo`,
//! - `draft:<command>` plays a local draft and arranges its deck area:
//!   `draft:booster`, `draft:picks=12`, `draft:hover=offer:0`,
//!   `draft:place=main:0:0>main:5:0`, `draft:sort=side:color`… (see
//!   `crate::draft_view::play::script`),
//! - `deck:<command>` shows Constructed and drives it: `deck:c:collection=SWE/NOR`,
//!   `deck:c:deck=SWE + NOR/Burn`, `deck:c:overview=SWE + NOR`,
//!   `deck:c:split=right` (see `crate::workspace::constructed`); any
//!   other step goes to the deck in the active tab: `deck:fill=60`,
//!   `deck:sort=main:free`, `deck:place=main:0:0>main:5:0`,
//!   `deck:hover=main:0:0`… (see `crate::deck_view::script`),
//! - `key:<keystroke>` dispatches a keystroke such as `cmd-b` or `cmd-k`
//!   (`comma` for `,`, which separates steps: `key:cmd-comma`),
//! - `move:<XxY>` moves the mouse with no button pressed,
//! - `down:<XxY>` / `up:<XxY>` press and release the left button,
//! - `drag:<XxY>` moves to the point in steps with the left button pressed,
//! - `drag-draw:<XxY>` moves there in 60 steps with the left button pressed,
//!   drawing a frame after each as a window on screen would, and prints how
//!   long each move took with its frame,
//! - `held:<keys>` holds `alt`, `ctrl`, `shift` or `cmd` for the mouse
//!   steps after it (`held:` lets go),
//! - `click:<XxY>`, `double:<XxY>`, `rclick:<XxY>`, `mclick:<XxY>` click a button,
//! - `scroll:<dy>` scrolls by `dy` points at the mouse (negative: down),
//! - `shot:<path.png>` renders the current frame offscreen and saves it
//!   (macOS and Windows; on Linux it says so and waits a second, for a
//!   screen grab instead),
//! - `frames:<ms>` draws a frame every 16 ms for that long without saving
//!   it, as a window on screen would, and writes the draw times to the
//!   render log,
//! - `mark:<text>` writes a line to the render log (`MTG_RENDER_LOG`),
//! - `bench:<n>` scrolls 120 points down at the mouse and draws, `n` times,
//!   and prints the draw times (mean, 95th percentile, max),
//! - `open:<path>` opens a file of the project, relative to its folder,
//! - `photo:<file>` shows Generate with Reference's question for that photo
//!   and the card open (no file dialog), `photo-role:<n>` picks the nth of
//!   its roles (from 0),
//! - `mse-import:<file.mse-set>` shows File ▸ Import ▸ Magic Set Editor
//!   Set's choices for that file (no file dialog),
//! - `mse-import-to:<dir>` imports the file shown into the set at `dir`
//!   (a new set if it has no `set.toml`) and shows the report,
//! - `type:<text>` types text into the focused input, `_` pressing enter,
//!   and writes how long each key took to the render log (to type in a
//!   card's TOML, click its TOML tab and take a shot first),
//! - `type-draw:<text>` types as `type:` and draws a frame after each key
//!   as a window on screen would (only the views that changed, unlike
//!   `frames:`, which draws every view), and writes each key's time with
//!   its frame to the render log,
//! - `size:<WxH>` resizes the window, such as `size:1024x768`,
//! - `info` prints the window's bounds and scale factor,
//! - `inline-prompts` draws later prompts (confirmations) in the
//!   window instead of as macOS alerts, so `shot:` shows them,
//! - `quit` exits.
//!
//! For example:
//! `MTG_SCREENSHOT_STEPS="wait:800,shot:/tmp/a.png,key:cmd-b,wait:300,shot:/tmp/b.png,quit"`.
//! Rendering offscreen needs no screen-recording permission.
//! `MTG_SCREENSHOT_MENU_BAR=1` draws the Windows and Linux menu bar on a
//! Mac too (`crate::menu_bar::shown`).

use std::{env, time::Duration};

use gpui_kit::*;

/// The mean, 95th percentile and slowest of some times in ms.
struct Timings(Vec<f64>);

impl Timings {
    fn of(mut times: Vec<f64>) -> Self {
        times.sort_by(f64::total_cmp);
        Self(times)
    }
}

impl std::fmt::Display for Timings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let times = &self.0;
        let mean = times.iter().sum::<f64>() / times.len().max(1) as f64;
        let p95 = times.get(times.len() * 95 / 100).copied().unwrap_or_default();
        let max = times.last().copied().unwrap_or_default();
        write!(f, "mean {mean:.1} ms, p95 {p95:.1} ms, max {max:.1} ms")
    }
}

fn parse_point(arg: &str) -> Option<Point<Pixels>> {
    let (x, y) = arg.split_once('x')?;
    Some(point(px(x.trim().parse().ok()?), px(y.trim().parse().ok()?)))
}

fn dispatch(window: AnyWindowHandle, event: PlatformInput, cx: &mut AsyncApp) {
    cx.update_window(window, |_, window, cx| {
        window.dispatch_event(event, cx);
    })
    .ok();
}

thread_local! {
    /// The keys `held:` holds, for the mouse steps after it.
    static HELD: std::cell::Cell<Modifiers> = std::cell::Cell::new(Modifiers::default());
}

fn mouse_move(position: Point<Pixels>, pressed_button: Option<MouseButton>) -> PlatformInput {
    MouseMoveEvent { position, pressed_button, modifiers: HELD.get() }.to_platform_input()
}

fn mouse_down(position: Point<Pixels>, button: MouseButton, click_count: usize) -> PlatformInput {
    MouseDownEvent { button, position, modifiers: HELD.get(), click_count, first_mouse: false }.to_platform_input()
}

fn mouse_up(position: Point<Pixels>, button: MouseButton, click_count: usize) -> PlatformInput {
    MouseUpEvent { button, position, modifiers: HELD.get(), click_count }.to_platform_input()
}

pub fn run_script(window: AnyWindowHandle, workspace: Entity<crate::workspace::Workspace>, cx: &mut App) {
    let Ok(script) = env::var("MTG_SCREENSHOT_STEPS") else {
        return;
    };
    let steps: Vec<String> =
        script.split(',').map(|step| step.trim().to_string()).filter(|step| !step.is_empty()).collect();
    cx.spawn(async move |cx| {
        // The editor's window, to return to; `window`, the one steps target.
        let (editor, mut window) = (window, window);
        let mut cursor = point(px(0.), px(0.));
        for step in steps {
            let (kind, arg) = step.split_once(':').unwrap_or((step.as_str(), ""));
            let position = parse_point(arg);
            match (kind, position) {
                ("editor", _) => window = editor,
                ("play", _) if arg.is_empty() => cx.update(crate::workspace::open_play_mode),
                ("play", _) => {
                    let command = arg.to_string();
                    cx.update(|cx| match crate::workspace::play_mode(cx) {
                        Some((_, view)) => view.update(cx, |view, cx| view.screenshot_play(&command, cx)),
                        None => eprintln!("screenshot: Play Mode isn't open"),
                    });
                }
                ("shortcuts", _) => match cx.update(|cx| crate::shortcuts::window(cx)) {
                    Some(page) => window = page,
                    None => eprintln!("screenshot: Keyboard Shortcuts isn't open"),
                },
                ("help", _) => {
                    cx.update_window(window, |_, window, cx| {
                        window.dispatch_action(Box::new(crate::workspace::OpenShortcuts), cx);
                    })
                    .ok();
                }
                ("simulator", _) => {
                    let Some((simulator, _)) = cx.update(|cx| crate::workspace::play_mode(cx)) else {
                        eprintln!("screenshot: Play Mode isn't open");
                        cx.update(|cx| cx.quit());
                        break;
                    };
                    window = simulator;
                }
                ("game", _) => {
                    let command = arg.to_string();
                    cx.update(|cx| match crate::workspace::play_mode(cx) {
                        Some((_, view)) => view.update(cx, |view, cx| view.screenshot_game(&command, cx)),
                        None => eprintln!("screenshot: Play Mode isn't open"),
                    });
                }
                ("cgame", _) => {
                    let command = arg.to_string();
                    cx.update(|cx| match crate::workspace::play_mode(cx) {
                        Some((_, view)) => view.update(cx, |view, cx| view.screenshot_constructed(&command, cx)),
                        None => eprintln!("screenshot: Play Mode isn't open"),
                    });
                }
                ("draft", _) => {
                    let command = arg.to_string();
                    cx.update(|cx| match crate::workspace::play_mode(cx) {
                        Some((_, view)) => view.update(cx, |view, cx| view.screenshot_draft(&command, cx)),
                        None => eprintln!("screenshot: Play Mode isn't open"),
                    });
                }
                ("deck", _) => {
                    let command = arg.to_string();
                    let Some((play, view)) = cx.update(|cx| crate::workspace::play_mode(cx)) else {
                        eprintln!("screenshot: Play Mode isn't open");
                        continue;
                    };
                    cx.update_window(play, |_, window, cx| {
                        view.update(cx, |view, cx| view.open_constructed_mode(cx));
                        match view.read(cx).constructed_view().cloned() {
                            Some(workspace) => workspace.update(cx, |workspace, cx| {
                                workspace.script_constructed(&command, window, cx);
                            }),
                            None => eprintln!("screenshot: deck:{command}: Play Mode has no Play library"),
                        }
                    })
                    .ok();
                }
                ("limited", _) => {
                    let command = arg.to_string();
                    if command == "open" {
                        cx.update(crate::workspace::open_limited_workspace);
                        continue;
                    }
                    let shown = cx.update(|cx| crate::workspace::limited_workspace(cx));
                    let Some((play, workspace)) = shown else {
                        eprintln!("screenshot: Limited's workspace isn't open");
                        continue;
                    };
                    cx.update_window(play, |_, window, cx| {
                        workspace.update(cx, |workspace, cx| workspace.script_limited(&command, window, cx));
                    })
                    .ok();
                }
                ("wait", _) => {
                    let ms = arg.parse().unwrap_or(500);
                    cx.background_executor().timer(Duration::from_millis(ms)).await;
                }
                ("key", _) => {
                    let Ok(keystroke) = Keystroke::parse(&arg.replace("comma", ",")) else {
                        eprintln!("screenshot: invalid keystroke {arg:?}");
                        continue;
                    };
                    cx.update_window(window, |_, window, cx| {
                        window.dispatch_keystroke(keystroke, cx);
                    })
                    .ok();
                }
                ("keyup", _) => {
                    if let Ok(keystroke) = Keystroke::parse(arg) {
                        dispatch(window, KeyUpEvent { keystroke }.to_platform_input(), cx);
                    }
                }
                ("scroll", _) => {
                    let dy: f32 = arg.parse().unwrap_or(-300.);
                    let event = ScrollWheelEvent {
                        position: cursor,
                        delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
                        modifiers: HELD.get(),
                        touch_phase: TouchPhase::Moved,
                    };
                    dispatch(window, event.to_platform_input(), cx);
                }
                ("held", _) => {
                    let modifiers = Modifiers {
                        alt: arg.contains("alt"),
                        control: arg.contains("ctrl"),
                        shift: arg.contains("shift"),
                        platform: arg.contains("cmd"),
                        ..Modifiers::default()
                    };
                    HELD.set(modifiers);
                    let event = ModifiersChangedEvent { modifiers, capslock: Capslock::default() };
                    dispatch(window, event.to_platform_input(), cx);
                }
                ("move", Some(to)) => {
                    dispatch(window, mouse_move(to, None), cx);
                    cursor = to;
                }
                ("down", Some(at)) => {
                    dispatch(window, mouse_move(at, None), cx);
                    dispatch(window, mouse_down(at, MouseButton::Left, 1), cx);
                    cursor = at;
                }
                ("up", Some(at)) => {
                    dispatch(window, mouse_up(at, MouseButton::Left, 1), cx);
                    cursor = at;
                }
                ("drag", Some(to)) => {
                    let from = cursor;
                    for i in 1..=12 {
                        let t = i as f32 / 12.;
                        let at = point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
                        dispatch(window, mouse_move(at, Some(MouseButton::Left)), cx);
                        cx.background_executor().timer(Duration::from_millis(16)).await;
                    }
                    cursor = to;
                }
                ("drag-draw", Some(to)) => {
                    let from = cursor;
                    let mut times = Vec::new();
                    for i in 1..=60 {
                        let at = from + (to - from) * (i as f32 / 60.);
                        let start = std::time::Instant::now();
                        dispatch(window, mouse_move(at, Some(MouseButton::Left)), cx);
                        cx.update_window(window, |_, window, cx| window.draw(cx).clear(cx)).ok();
                        times.push(start.elapsed().as_secs_f64() * 1000.);
                        cx.background_executor().timer(Duration::from_millis(16)).await;
                    }
                    eprintln!("screenshot: drag of 60 frames: {}", Timings::of(times));
                    cursor = to;
                }
                ("click" | "double" | "rclick" | "mclick", Some(at)) => {
                    let button = match kind {
                        "rclick" => MouseButton::Right,
                        "mclick" => MouseButton::Middle,
                        _ => MouseButton::Left,
                    };
                    dispatch(window, mouse_move(at, None), cx);
                    for count in 1..=if kind == "double" { 2 } else { 1 } {
                        dispatch(window, mouse_down(at, button, count), cx);
                        dispatch(window, mouse_up(at, button, count), cx);
                    }
                    cursor = at;
                }
                ("frames", _) => {
                    let until = std::time::Instant::now() + Duration::from_millis(arg.parse().unwrap_or(1000));
                    let mut times = Vec::new();
                    while std::time::Instant::now() < until {
                        let start = std::time::Instant::now();
                        cx.update_window(window, |_, window, cx| {
                            window.refresh();
                            window.draw(cx).clear(cx);
                        })
                        .ok();
                        times.push(start.elapsed().as_secs_f64() * 1000.);
                        cx.background_executor().timer(Duration::from_millis(16)).await;
                    }
                    crate::card_image::log(format_args!("frames: {}", Timings::of(times)));
                }
                ("mark", _) => crate::card_image::log(format_args!("mark: {arg}")),
                ("bench", _) => {
                    // Scrolls 120 points at the mouse and draws, `n` times.
                    let frames: usize = arg.parse().unwrap_or(60);
                    let mut times = Vec::with_capacity(frames);
                    for i in 0..frames {
                        // With keys held it may zoom: down and up again.
                        let held = HELD.get();
                        let dy = if held.modified() && i % 40 >= 20 {
                            12.
                        } else if held.modified() {
                            -12.
                        } else {
                            -120.
                        };
                        let event = ScrollWheelEvent {
                            position: cursor,
                            delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
                            modifiers: held,
                            touch_phase: TouchPhase::Moved,
                        };
                        dispatch(window, event.to_platform_input(), cx);
                        let start = std::time::Instant::now();
                        cx.update_window(window, |_, window, cx| {
                            window.refresh();
                            window.draw(cx).clear(cx);
                        })
                        .ok();
                        times.push(start.elapsed().as_secs_f64() * 1000.);
                    }
                    eprintln!("screenshot: bench {frames} frames: {}", Timings::of(times));
                }
                ("shot", _) => {
                    let path = arg.to_string();
                    let start = std::time::Instant::now();
                    let result = cx.update_window(window, |_, window, cx| {
                        // Draw any pending changes before reading the frame.
                        window.refresh();
                        window.draw(cx).clear(cx);
                        window.render_to_image()
                    });
                    match result {
                        Ok(Ok(image)) => match image.save(&path) {
                            Ok(()) => {
                                eprintln!("screenshot: saved {path} (drawn in {} ms)", start.elapsed().as_millis())
                            }
                            Err(error) => eprintln!("screenshot: could not save {path}: {error}"),
                        },
                        // GPUI renders offscreen on macOS and Windows only: on
                        // Linux, say which shot it was and hold still for a
                        // second, so a screen grab of the display can stand
                        // in for it (script/smoke-linux gui).
                        Ok(Err(error)) | Err(error) => {
                            eprintln!("screenshot: could not render {path}: {error}");
                            cx.background_executor().timer(Duration::from_millis(1000)).await;
                        }
                    }
                }
                ("open", _) => {
                    let relative = arg.to_string();
                    let workspace = workspace.clone();
                    cx.update_window(window, |_, window, cx| {
                        workspace.update(cx, |workspace, cx| {
                            let path = workspace.root_path(cx).join(&relative);
                            workspace.open_path(path, window, cx);
                        })
                    })
                    .ok();
                }
                ("photo-role", _) => {
                    let n = arg.parse().unwrap_or_default();
                    cx.update(|cx| workspace.update(cx, |workspace, cx| workspace.screenshot_role(n, cx)));
                }
                ("photo", _) => {
                    let file = std::path::PathBuf::from(arg);
                    let workspace = workspace.clone();
                    cx.update_window(window, |_, window, cx| {
                        workspace.update(cx, |workspace, cx| workspace.screenshot_photo(file, window, cx))
                    })
                    .ok();
                }
                ("mse-import" | "mse-import-to", _) => {
                    let path = std::path::PathBuf::from(arg);
                    let workspace = workspace.clone();
                    let import = kind == "mse-import-to";
                    cx.update_window(window, |_, window, cx| {
                        workspace.update(cx, |workspace, cx| {
                            if import {
                                workspace.screenshot_import_to(path, window, cx);
                            } else {
                                workspace.offer_import(path, window, cx);
                            }
                        })
                    })
                    .ok();
                }
                ("type", _) => {
                    let mut times = Vec::new();
                    for ch in arg.chars() {
                        let key = match ch {
                            ' ' => "space".to_string(),
                            '_' => "enter".to_string(),
                            '/' => "/".to_string(),
                            ch => ch.to_string(),
                        };
                        if let Ok(keystroke) = Keystroke::parse(&key) {
                            let keystroke = Keystroke { key_char: (ch != '_').then(|| ch.to_string()), ..keystroke };
                            let start = std::time::Instant::now();
                            cx.update_window(window, |_, window, cx| {
                                window.dispatch_keystroke(keystroke, cx);
                            })
                            .ok();
                            times.push(start.elapsed().as_secs_f64() * 1000.);
                        }
                    }
                    crate::card_image::log(format_args!("typed {} keys: {}", times.len(), Timings::of(times)));
                }
                ("type-draw", _) => {
                    let mut times = Vec::new();
                    for ch in arg.chars() {
                        let key = match ch {
                            ' ' => "space".to_string(),
                            '_' => "enter".to_string(),
                            ch => ch.to_string(),
                        };
                        let Ok(keystroke) = Keystroke::parse(&key) else { continue };
                        let keystroke = Keystroke { key_char: (ch != '_').then(|| ch.to_string()), ..keystroke };
                        let start = std::time::Instant::now();
                        cx.update_window(window, |_, window, cx| {
                            window.dispatch_keystroke(keystroke, cx);
                            window.draw(cx).clear(cx);
                        })
                        .ok();
                        times.push(start.elapsed().as_secs_f64() * 1000.);
                        cx.background_executor().timer(Duration::from_millis(16)).await;
                    }
                    crate::card_image::log(format_args!("typed and drew {} keys: {}", times.len(), Timings::of(times)));
                }
                ("size", Some(to)) => {
                    cx.update_window(window, |_, window, _| window.resize(size(to.x, to.y))).ok();
                }
                ("info", _) => {
                    cx.update_window(window, |_, window, _| {
                        eprintln!(
                            "screenshot: bounds {:?}, scale {}, viewport {:?}",
                            window.bounds(),
                            window.scale_factor(),
                            window.viewport_size()
                        );
                    })
                    .ok();
                }
                ("inline-prompts", _) => {
                    cx.update(|cx| cx.set_prompt_builder(fallback_prompt_renderer));
                }
                ("quit", _) => {
                    cx.update(|cx| cx.quit());
                }
                (other, _) => eprintln!("screenshot: bad step {other:?} {arg:?}"),
            }
        }
    })
    .detach();
}
