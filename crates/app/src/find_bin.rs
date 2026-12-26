//! Finding the CLIs the backends run (`codex`, `claude`, `mflux-generate`):
//! a path in a setting (or its environment variable, [`crate::settings`]),
//! else the `PATH`, else the places they are often installed, for when the
//! app is started from Finder or the Dock with a short `PATH`; and
//! [`command`], which runs one.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The executable `name`: the file the `setting` names if it is set (else
/// nothing), or the first `name` on the `PATH` or in `known_places` (`~/`
/// is the home folder), where the run looks there ([`looks_around`]). On
/// Windows, `name.exe` and `name.cmd` (npm's shims) count too.
pub fn find(setting: crate::settings::Key, name: &str, known_places: &[&str]) -> Option<PathBuf> {
    if let Some(bin) = crate::settings::get_opt(setting) {
        return Some(PathBuf::from(bin)).filter(|bin| bin.is_file());
    }
    let scripted = std::env::var_os("MTG_SCREENSHOT_STEPS").is_some();
    if !looks_around(scripted, std::env::var("MTG_SCREENSHOT_AI").ok().as_deref()) {
        return None;
    }
    let home = dirs::home_dir().unwrap_or_default();
    let names: &[String] = &if cfg!(windows) {
        vec![format!("{name}.exe"), format!("{name}.cmd"), name.to_string()]
    } else {
        vec![name.to_string()]
    };
    std::env::var_os("PATH")
        .map(|path| {
            std::env::split_paths(&path)
                .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
        .into_iter()
        .chain(known_places.iter().map(|place| match place.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(place),
        }))
        .find(|bin| bin.is_file())
}

/// Whether a run looks for the CLIs by itself, on the `PATH` and in the
/// known places. A run scripted by `MTG_SCREENSHOT_STEPS`
/// (`crate::screenshot`) doesn't, unless `MTG_SCREENSHOT_AI` is on: a CLI
/// found there is the user's own and signed in, so a scripted click (a
/// draft started with LLM bots, a message sent to the agent) would send
/// real requests on their account. A path named in a setting is used
/// either way.
pub(crate) fn looks_around(scripted: bool, allowed: Option<&str>) -> bool {
    !scripted || allowed.is_some_and(crate::settings::parse_bool)
}

/// A command running `bin` (found by [`find`]) with no console window
/// ([`card::platform::command`]). On Windows an npm shim (`codex.cmd`,
/// `claude.cmd`) runs as `node <its script>`: started as itself it would
/// go through `cmd.exe`, whose 8,191-character command line can't hold the
/// agent's instructions, and which can't take an argument with a newline.
pub fn command(bin: &Path) -> Command {
    if cfg!(windows)
        && let Some(script) = npm_shim_script(bin)
    {
        let node = bin.with_file_name("node.exe");
        let mut command = card::platform::command(if node.is_file() { node } else { PathBuf::from("node") });
        command.arg(script);
        return command;
    }
    card::platform::command(bin)
}

/// PowerShell in a console window of its own, for running steps by hand.
#[cfg(windows)]
pub fn terminal() -> Command {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let mut command = Command::new("powershell.exe");
    command.arg("-NoExit").creation_flags(CREATE_NEW_CONSOLE);
    command
}

/// The script an npm shim (`name.cmd`, from npm's cmd-shim) runs with
/// Node, if `bin` is one: its `"%dp0%\node_modules\…\cli.js"`.
fn npm_shim_script(bin: &Path) -> Option<PathBuf> {
    let extension = bin.extension()?.to_string_lossy().to_ascii_lowercase();
    if extension != "cmd" {
        return None;
    }
    let script = shim_script_in(&std::fs::read_to_string(bin).ok()?)?;
    Some(bin.parent()?.join(script)).filter(|script| script.is_file())
}

/// The script's path, relative to the shim's folder, in an npm shim's text.
fn shim_script_in(text: &str) -> Option<String> {
    text.split('"')
        .filter_map(|part| part.strip_prefix("%dp0%\\").or_else(|| part.strip_prefix("%~dp0\\")))
        .rfind(|rest| [".js", ".mjs", ".cjs"].iter().any(|ext| rest.to_ascii_lowercase().ends_with(ext)))
        .map(|rest| rest.replace('\\', std::path::MAIN_SEPARATOR_STR))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screenshot_run_finds_no_cli_by_itself_unless_allowed() {
        assert!(looks_around(false, None));
        assert!(!looks_around(true, None));
        assert!(!looks_around(true, Some("0")) && !looks_around(true, Some("")));
        assert!(looks_around(true, Some("1")));
    }

    #[test]
    fn finds_the_script_in_an_npm_shim() {
        // What `npm install -g @openai/codex` writes as codex.cmd.
        let shim = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\r\n\
            IF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n  SET PATHEXT=%PATHEXT:;.JS;=;%\r\n)\r\n\r\n\
            endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@openai\\codex\\bin\\codex.js\" %*\r\n";
        let sep = std::path::MAIN_SEPARATOR_STR;
        assert_eq!(shim_script_in(shim).unwrap(), ["node_modules", "@openai", "codex", "bin", "codex.js"].join(sep));
        assert_eq!(shim_script_in("@echo off\r\n\"C:\\tools\\real.exe\" %*\r\n"), None);
    }
}
