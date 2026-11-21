//! Finding the CLIs the backends run (`codex`, `claude`, `mflux-generate`):
//! a path in a setting (or its environment variable, [`crate::settings`]),
//! else the `PATH`, else the places they are often installed, for when the
//! app is started from Finder or the Dock with a short `PATH`.

use std::path::PathBuf;

/// The executable `name`: the file the `setting` names if it is set (else
/// nothing), or the first `name` on the `PATH` or in `known_places` (`~/`
/// is the home folder). On Windows, `name.exe` and `name.cmd` (npm's shims)
/// count too.
pub fn find(setting: crate::settings::Key, name: &str, known_places: &[&str]) -> Option<PathBuf> {
    if let Some(bin) = crate::settings::get_opt(setting) {
        return Some(PathBuf::from(bin)).filter(|bin| bin.is_file());
    }
    let home = dirs::home_dir().unwrap_or_default();
    let names: &[String] = &if cfg!(windows) {
        vec![format!("{name}.exe"), format!("{name}.cmd"), name.to_string()]
    } else {
        vec![name.to_string()]
    };
    std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).flat_map(|dir| names.iter().map(move |name| dir.join(name))).collect())
        .unwrap_or_else(Vec::new)
        .into_iter()
        .chain(known_places.iter().map(|place| match place.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(place),
        }))
        .find(|bin| bin.is_file())
}
