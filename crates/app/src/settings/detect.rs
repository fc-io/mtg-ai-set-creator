//! What's installed, for the Settings tab: the Codex CLI (its version,
//! sign-in and image generation), the Claude CLI and mflux. It runs the
//! tools (`--version`, `codex login status`), so call it off the main
//! thread.

use std::path::Path;
use std::process::Stdio;

/// One tool's line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Whether it can be used.
    pub ok: bool,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub codex: Option<Found>,
    pub claude: Option<Found>,
    pub mflux: Option<Found>,
}

/// Each tool checked at once: each is a Node CLI or two that takes a
/// moment to start, so they run side by side rather than one after
/// another.
pub fn detect() -> Report {
    std::thread::scope(|scope| {
        let codex = scope.spawn(codex);
        let claude = scope.spawn(claude);
        let mflux = mflux();
        Report { codex: codex.join().ok(), claude: claude.join().ok(), mflux: Some(mflux) }
    })
}

fn codex() -> Found {
    let Some(bin) = crate::agent::codex_cli::find_codex() else {
        return Found { ok: false, text: "Codex CLI not found".into() };
    };
    let (version, login, images_on) = std::thread::scope(|scope| {
        let login =
            scope.spawn(|| crate::find_bin::command(&bin).args(["login", "status"]).stdin(Stdio::null()).output().ok());
        let images_on = scope.spawn(|| crate::art::codex::image_generation_on(&bin));
        (version(&bin), login.join().ok().flatten(), images_on.join().unwrap_or(false))
    });
    let version = version.map(|v| format!(" ({v})")).unwrap_or_default();
    let signed_in = match login {
        Some(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
            if text.contains("ChatGPT") { "signed in with ChatGPT" } else { "signed in with an API key" }
        }
        _ => "not signed in (run codex login)",
    };
    let images =
        if images_on { "image generation on" } else { "image generation off (codex features enable image_generation)" };
    Found { ok: !signed_in.starts_with("not"), text: format!("Codex CLI found{version}, {signed_in}, {images}") }
}

fn claude() -> Found {
    match crate::agent::claude_cli::find_claude() {
        Some(bin) => {
            let version = version(&bin).map(|v| format!(" ({v})")).unwrap_or_default();
            Found { ok: true, text: format!("Claude CLI found{version}") }
        }
        None => Found { ok: false, text: "Claude CLI not found".into() },
    }
}

fn mflux() -> Found {
    match crate::art::mflux::find() {
        Some(bin) => Found { ok: true, text: format!("mflux found ({})", bin.display()) },
        None => Found { ok: false, text: "mflux not installed (uv tool install mflux)".into() },
    }
}

/// `bin --version`'s version number.
fn version(bin: &Path) -> Option<String> {
    let out =
        crate::find_bin::command(bin).arg("--version").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    version_in(&String::from_utf8_lossy(&out.stdout))
}

/// The first word that starts with a digit: `codex-cli 0.170.0` → `0.170.0`.
pub(super) fn version_in(text: &str) -> Option<String> {
    text.split_whitespace().find(|word| word.starts_with(|c: char| c.is_ascii_digit())).map(String::from)
}
