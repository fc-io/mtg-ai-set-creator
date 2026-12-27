//! Whether this computer has a git the app can use. The app runs the
//! `git` command and doesn't bring one: a set's history needs it
//! ([`HISTORY`] or newer), and sharing on GitHub needs one that can merge
//! in memory ([`SHARING`], `git merge-tree --write-tree`).
//!
//! [`check`] looks, and says what is wrong ([`Git`]) in words a person can
//! act on ([`Git::headline`], [`Git::lost`], [`Git::help`]), with how to
//! get git on this computer ([`Platform`]). It starts one or two short
//! processes: call it off the UI thread. It looks again each time, so a
//! git installed meanwhile is found without a restart.
//!
//! macOS has a `/usr/bin/git` on every Mac: until Apple's Command Line
//! Tools (or Xcode) are installed it is a stand-in that opens Apple's
//! installer when run. The app never runs that one: [`program`], which
//! every git command starts from ([`crate::git::command`]), asks
//! `xcode-select -p` first, which opens nothing.
//!
//! A git just installed may be in no folder of the `PATH` the app was
//! started with (Git for Windows adds its folder to new programs' only), so
//! where the installers put it is looked at too ([`Machine::places`]).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// The oldest git a set's history works with (`git init --initial-branch`).
pub const HISTORY: Version = Version(2, 28, 0);
/// The oldest git that can merge as syncing does (`git merge-tree
/// --write-tree`).
pub const SHARING: Version = Version(2, 38, 0);

/// Where to get Git for Windows.
pub const WINDOWS_PAGE: &str = "https://git-scm.com/download/win";
/// Git's own list of how to install it, for any other system.
const PAGE: &str = "https://git-scm.com/downloads";
/// macOS's Software Update, which updates the Command Line Tools.
const SOFTWARE_UPDATE: &str = "x-apple.systempreferences:com.apple.Software-Update-Settings.extension";
/// The newest git for Ubuntu releases that come with one too old.
const UBUNTU_PPA: &str = "sudo add-apt-repository ppa:git-core/ppa && sudo apt update && sudo apt install git";

/// A git's version: `2.34.1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.0, self.1)?;
        if self.2 > 0 { write!(f, ".{}", self.2) } else { Ok(()) }
    }
}

impl Version {
    /// Of `git --version`'s answer: "git version 2.54.0 (Apple Git-157)",
    /// "git version 2.45.1.windows.1", "git version 2.38.0-rc1".
    pub fn parse(answer: &str) -> Option<Version> {
        let number = answer.trim().strip_prefix("git version ")?.split_whitespace().next()?;
        let mut parts = number.split(['.', '-']).map(|part| part.parse::<u32>().ok());
        let (major, minor) = (parts.next()??, parts.next()??);
        Some(Version(major, minor, parts.next().flatten().unwrap_or(0)))
    }
}

/// The git of this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Git {
    /// There is none.
    Missing,
    /// Only macOS's stand-in: the Command Line Tools aren't installed.
    Stub,
    /// There is one, but it doesn't run: what it said (Xcode's license not
    /// accepted, a broken installation).
    Broken(String),
    /// Older than [`SHARING`].
    Old(Version),
    Fine(Version),
}

/// Something to press that helps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Apple's own installer of the Command Line Tools
    /// ([`open_apple_installer`]).
    AppleInstaller,
    /// A page or a settings pane to open.
    Open { label: &'static str, url: &'static str },
}

impl Act {
    pub fn label(self) -> &'static str {
        match self {
            Act::AppleInstaller => "Install Command Line Tools…",
            Act::Open { label, .. } => label,
        }
    }
}

/// How to get a git that works, on one platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Help {
    pub say: String,
    pub act: Option<Act>,
    /// A command to copy into a terminal.
    pub command: Option<String>,
}

/// A computer's system, as far as installing git differs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
    Linux(Distro),
}

/// Which package manager a Linux has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distro {
    Apt,
    /// Ubuntu, or made from it; `old` when its own git is older than
    /// [`SHARING`] (22.04 and before: 2.34).
    Ubuntu {
        old: bool,
    },
    Dnf,
    Zypper,
    Pacman,
    NixOs,
    Other,
}

impl Distro {
    /// Of `/etc/os-release`'s text.
    pub fn of(os_release: &str) -> Distro {
        let get = |key: &str| {
            let value = os_release.lines().find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='));
            value.unwrap_or_default().trim_matches(['"', '\'']).to_ascii_lowercase()
        };
        let (id, like) = (get("ID"), get("ID_LIKE"));
        let ids: Vec<&str> = std::iter::once(id.as_str()).chain(like.split_whitespace()).collect();
        let is = |names: &[&str]| ids.iter().any(|id| names.contains(id));
        if is(&["nixos"]) {
            Distro::NixOs
        } else if is(&["ubuntu"]) {
            // Linux Mint and others say which Ubuntu they are made from.
            let codename = match get("UBUNTU_CODENAME") {
                name if name.is_empty() => get("VERSION_CODENAME"),
                name => name,
            };
            let old = ["trusty", "xenial", "bionic", "focal", "jammy"].contains(&codename.as_str());
            Distro::Ubuntu { old }
        } else if is(&["debian"]) {
            Distro::Apt
        } else if is(&["fedora", "rhel", "centos"]) {
            Distro::Dnf
        } else if is(&["suse", "opensuse", "opensuse-tumbleweed", "opensuse-leap"]) {
            Distro::Zypper
        } else if is(&["arch", "archlinux"]) {
            Distro::Pacman
        } else {
            Distro::Other
        }
    }
}

impl Platform {
    /// This computer's.
    pub fn this() -> Platform {
        if cfg!(target_os = "macos") {
            Platform::Mac
        } else if cfg!(windows) {
            Platform::Windows
        } else {
            let text =
                ["/etc/os-release", "/usr/lib/os-release"].iter().find_map(|at| std::fs::read_to_string(at).ok());
            Platform::Linux(Distro::of(&text.unwrap_or_default()))
        }
    }
}

impl Git {
    /// Whether a set's history works with it.
    pub fn has_history(&self) -> bool {
        matches!(self, Git::Old(version) | Git::Fine(version) if *version >= HISTORY)
    }

    /// Whether sharing on GitHub works with it.
    pub fn can_share(&self) -> bool {
        matches!(self, Git::Fine(_))
    }

    /// Which problem it is, to remember that its notice was put away:
    /// another version too old is another problem. None when it is fine.
    pub fn problem(&self) -> Option<String> {
        match self {
            Git::Missing => Some("missing".into()),
            Git::Stub => Some("stub".into()),
            Git::Broken(_) => Some("broken".into()),
            Git::Old(version) => Some(format!("old {version}")),
            Git::Fine(_) => None,
        }
    }

    /// What is wrong, in a sentence.
    pub fn headline(&self) -> String {
        match self {
            Git::Missing => "Git isn't installed on this computer.".into(),
            Git::Stub => {
                "Git isn't installed on this Mac: it comes with Apple's Command Line Tools, which aren't there.".into()
            }
            Git::Broken(said) if said.is_empty() => "Git is installed, but it doesn't run.".into(),
            Git::Broken(said) => format!("Git is installed, but it doesn't run: {said}"),
            Git::Old(version) if self.has_history() => {
                format!("Git {version} is too old for sharing: that needs Git {SHARING} or newer.")
            }
            Git::Old(version) => format!("Git {version} is too old: the app needs Git {SHARING} or newer."),
            Git::Fine(version) => format!("Git {version} works."),
        }
    }

    /// What doesn't work without, and what does.
    pub fn lost(&self) -> &'static str {
        match self {
            Git::Fine(_) => "",
            _ if self.has_history() => {
                "Sharing on GitHub, syncing and opening from GitHub wait for a newer one. The history works, and your cards \
                 and decks are saved as always."
            }
            _ => {
                "Without it no versions are kept (Set History, Set News, a file's History), nothing can be shared on \
                 GitHub or opened from it, and drafts aren't pinned to a version. Your cards and decks are still saved, \
                 and the history starts by itself once Git is there."
            }
        }
    }

    /// How to get one that works, on `platform`.
    pub fn help(&self, platform: &Platform) -> Help {
        let missing = matches!(self, Git::Missing | Git::Stub);
        let help = |say: &str, act: Option<Act>, command: Option<&str>| Help {
            say: say.into(),
            act,
            command: command.map(Into::into),
        };
        if let Git::Broken(said) = self {
            return if *platform == Platform::Mac && said.to_lowercase().contains("license") {
                help("Accept Apple's license in Terminal:", None, Some("sudo xcodebuild -license accept"))
            } else {
                let act = Act::Open { label: "Open Git's Download Page", url: PAGE };
                help("Install Git again, or look at what it says in a terminal:", Some(act), Some("git --version"))
            };
        }
        match platform {
            Platform::Mac if missing => help(
                "Install Apple's Command Line Tools, which bring Git, with Apple's own installer (free, a few minutes).",
                Some(Act::AppleInstaller),
                None,
            ),
            Platform::Mac => help(
                "Update the Command Line Tools in Software Update; if your Git is Homebrew's, update it in Terminal:",
                Some(Act::Open { label: "Open Software Update", url: SOFTWARE_UPDATE }),
                Some("brew upgrade git"),
            ),
            Platform::Windows => help(
                "Install Git for Windows (its installer's own choices are fine), or run this in a terminal:",
                Some(Act::Open { label: "Download Git for Windows", url: WINDOWS_PAGE }),
                Some(if missing { "winget install --id Git.Git" } else { "winget upgrade --id Git.Git" }),
            ),
            Platform::Linux(distro) => {
                let install = "Install it in a terminal:";
                let update = "Update it in a terminal:";
                let say = if missing { install } else { update };
                match distro {
                    Distro::Ubuntu { old: true } => help(
                        "This system's own Git is too old for sharing; Git's own package archive has the newest. In a \
                         terminal:",
                        None,
                        Some(UBUNTU_PPA),
                    ),
                    Distro::Ubuntu { old: false } | Distro::Apt if missing => {
                        help(install, None, Some("sudo apt install git"))
                    }
                    Distro::Ubuntu { old: false } => help(update, None, Some(UBUNTU_PPA)),
                    // Debian 11 and older have none new enough of their own.
                    Distro::Apt => help(
                        "Update it in a terminal (Debian has a new enough one from version 12):",
                        None,
                        Some("sudo apt update && sudo apt install git"),
                    ),
                    Distro::Dnf if missing => help(say, None, Some("sudo dnf install git")),
                    Distro::Dnf => help(say, None, Some("sudo dnf upgrade git")),
                    Distro::Zypper if missing => help(say, None, Some("sudo zypper install git")),
                    Distro::Zypper => help(say, None, Some("sudo zypper update git")),
                    Distro::Pacman if missing => help(say, None, Some("sudo pacman -S git")),
                    Distro::Pacman => help(say, None, Some("sudo pacman -Syu git")),
                    Distro::NixOs => help(
                        "Add git to environment.systemPackages, or install it for yourself in a terminal:",
                        None,
                        Some("nix-env -iA nixos.git"),
                    ),
                    Distro::Other => help(
                        "Install the git package with your system's package manager.",
                        Some(Act::Open { label: "How to Install Git", url: PAGE }),
                        None,
                    ),
                }
            }
        }
    }

    /// All of it as plain text, for an error: what is wrong and how to fix
    /// it on this computer.
    pub fn told(&self) -> String {
        let help = self.help(&Platform::this());
        let mut text = format!("{} {}", self.headline(), help.say);
        if let Some(command) = &help.command {
            text.push_str(&format!(" `{command}`"));
        }
        match help.act {
            Some(Act::AppleInstaller) => text.push_str(" In Terminal: `xcode-select --install`"),
            Some(Act::Open { url, .. }) if url.starts_with("https:") => text.push_str(&format!(" ({url})")),
            _ => {}
        }
        text
    }
}

/// Where git is looked for.
#[derive(Clone, Debug, Default)]
pub struct Machine {
    /// The app's `PATH`.
    pub path: Option<OsString>,
    /// macOS's `git` that may be a stand-in, and its `xcode-select`.
    pub apple: Option<(PathBuf, PathBuf)>,
    /// Where installers put git, for when the `PATH` has none.
    pub places: Vec<PathBuf>,
}

impl Machine {
    fn this() -> Machine {
        #[cfg(any(test, feature = "local-remotes"))]
        if let Some(machine) = STAND_IN.with(|machine| machine.borrow().clone()) {
            return machine;
        }
        let apple = cfg!(target_os = "macos").then(|| ("/usr/bin/git".into(), "/usr/bin/xcode-select".into()));
        let places = if cfg!(target_os = "macos") {
            ["/opt/homebrew/bin/git", "/usr/local/bin/git", "/opt/local/bin/git"].map(PathBuf::from).to_vec()
        } else if cfg!(windows) {
            let under = |var: &str, rest: &str| Some(PathBuf::from(std::env::var_os(var)?).join(rest));
            [
                under("ProgramFiles", "Git\\cmd\\git.exe"),
                under("ProgramW6432", "Git\\cmd\\git.exe"),
                under("LOCALAPPDATA", "Programs\\Git\\cmd\\git.exe"),
            ]
            .into_iter()
            .flatten()
            .collect()
        } else {
            Vec::new()
        };
        Machine { path: crate::git::path(), apple, places }
    }

    /// The git to run; [`Git::Missing`] or [`Git::Stub`] when there's none.
    fn find(&self) -> Result<PathBuf, Git> {
        let name = if cfg!(windows) { "git.exe" } else { "git" };
        let on_path = self.path.iter().flat_map(std::env::split_paths);
        // Never one in the folder git runs in, a set's (`crate::git`).
        let on_path = on_path.filter(|dir| !crate::git::entry_from_the_folder(&dir.to_string_lossy(), cfg!(windows)));
        let mut stub = false;
        for git in on_path.map(|dir| dir.join(name)).chain(self.places.iter().cloned()) {
            if !is_program(&git) {
                continue;
            }
            match &self.apple {
                Some((apple, select)) if *apple == git && !has_tools(select) => stub = true,
                _ => return Ok(git),
            }
        }
        Err(if stub { Git::Stub } else { Git::Missing })
    }
}

fn is_program(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else { return false };
    #[cfg(unix)]
    let runs = std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o111 != 0;
    #[cfg(not(unix))]
    let runs = true;
    meta.is_file() && runs
}

#[cfg(not(any(test, feature = "local-remotes")))]
static TOOLS: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);

#[cfg(any(test, feature = "local-remotes"))]
thread_local! {
    static STAND_IN: std::cell::RefCell<Option<Machine>> = const { std::cell::RefCell::new(None) };
    static TOOLS: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

fn known_tools() -> Option<bool> {
    #[cfg(any(test, feature = "local-remotes"))]
    return TOOLS.with(std::cell::Cell::get);
    #[cfg(not(any(test, feature = "local-remotes")))]
    return *TOOLS.lock().unwrap_or_else(|e| e.into_inner());
}

fn set_known_tools(tools: Option<bool>) {
    #[cfg(any(test, feature = "local-remotes"))]
    TOOLS.with(|known| known.set(tools));
    #[cfg(not(any(test, feature = "local-remotes")))]
    {
        *TOOLS.lock().unwrap_or_else(|e| e.into_inner()) = tools;
    }
}

/// Whether Apple's Command Line Tools or Xcode are installed, with a git
/// in them: `xcode-select -p` says where (or fails), and opens nothing.
/// Asked once, then again at each [`check`].
fn has_tools(select: &Path) -> bool {
    if let Some(known) = known_tools() {
        return known;
    }
    let output = crate::platform::command(select).arg("-p").stdin(Stdio::null()).output();
    let tools = output.is_ok_and(|output| {
        let dir = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        // A folder it still names may be gone (Xcode deleted).
        output.status.success() && !dir.is_empty() && is_program(&Path::new(&dir).join("usr/bin/git"))
    });
    set_known_tools(Some(tools));
    tools
}

/// The program every git command of the app runs. With no git, a path
/// that names nothing: the command fails to start at once, and never opens
/// Apple's installer.
pub fn program() -> PathBuf {
    let nothing = if cfg!(windows) { "C:\\git is not installed" } else { "/git is not installed" };
    Machine::this().find().unwrap_or_else(|_| nothing.into())
}

/// Why a git command didn't start.
pub fn not_started() -> String {
    match Machine::this().find() {
        Ok(_) => "couldn't run git".into(),
        Err(git) => git.headline().trim_end_matches('.').to_owned(),
    }
}

/// Whether there's a git to run at all, whatever its version: a look at
/// the disk (on a Mac without the tools, `xcode-select` once).
pub fn installed() -> bool {
    Machine::this().find().is_ok()
}

/// Looks at the computer's git, afresh each time. Not on the UI thread:
/// it runs `git --version`.
pub fn check() -> Git {
    set_known_tools(None);
    let program = match Machine::this().find() {
        Ok(program) => program,
        Err(git) => return git,
    };
    match crate::platform::command(program).arg("--version").stdin(Stdio::null()).output() {
        Ok(output) => {
            let answer = String::from_utf8_lossy(&output.stdout);
            match Version::parse(&answer).filter(|_| output.status.success()) {
                Some(version) if version < SHARING => Git::Old(version),
                Some(version) => Git::Fine(version),
                None => {
                    let said = String::from_utf8_lossy(&output.stderr);
                    let line = said.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
                    Git::Broken(line.chars().take(200).collect())
                }
            }
        }
        Err(err) => Git::Broken(err.to_string()),
    }
}

/// [`check`]; an error saying what to do unless sharing works with it.
pub fn check_sharing() -> anyhow::Result<()> {
    let git = check();
    anyhow::ensure!(git.can_share(), "{}", git.told());
    Ok(())
}

/// Opens Apple's installer of the Command Line Tools: only ever when the
/// person asked for it. It returns at once; the installer is macOS's own
/// window.
pub fn open_apple_installer() -> anyhow::Result<()> {
    if cfg!(any(test, feature = "local-remotes")) {
        anyhow::bail!("never in a test");
    }
    let output = crate::platform::command("/usr/bin/xcode-select").arg("--install").stdin(Stdio::null()).output()?;
    let said = String::from_utf8_lossy(&output.stderr);
    anyhow::ensure!(output.status.success(), "Apple's installer didn't open: {}", said.trim());
    Ok(())
}

/// Tests only: this thread's computer is `machine`, until dropped.
#[cfg(any(test, feature = "local-remotes"))]
pub struct StandIn(Option<Machine>);

#[cfg(any(test, feature = "local-remotes"))]
impl StandIn {
    pub fn new(machine: Machine) -> StandIn {
        set_known_tools(None);
        StandIn(STAND_IN.with(|now| now.replace(Some(machine))))
    }

    /// A computer whose only git would be in the folder `bin` (which may be
    /// empty: no git).
    pub fn with_path(bin: &Path) -> StandIn {
        Self::new(Machine { path: Some(bin.into()), ..Default::default() })
    }
}

#[cfg(any(test, feature = "local-remotes"))]
impl Drop for StandIn {
    fn drop(&mut self) {
        set_known_tools(None);
        STAND_IN.with(|now| *now.borrow_mut() = self.0.take());
    }
}

/// Tests only: a stand-in git at `bin/git`, which says it is `version` and
/// is the computer's git in everything else, but for what came later: one
/// before 2.38 can't `merge-tree --write-tree`, one before 2.28 not
/// `init --initial-branch`.
#[cfg(all(any(test, feature = "local-remotes"), unix))]
pub fn write_git(bin: &Path, version: Version) {
    let real = Machine { path: crate::git::path(), ..Default::default() }.find().expect("a git to test with");
    let mut script = format!("#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'git version {version}'; exit 0; fi\n");
    let refuse = |flag: &str, why: &str| {
        format!("for arg in \"$@\"; do case \"$arg\" in {flag}) echo '{why}' >&2; exit 129;; esac; done\n")
    };
    if version < SHARING {
        script += &refuse("--write-tree", "usage: git merge-tree <base-tree> <branch1> <branch2>");
    }
    if version < HISTORY {
        script += &refuse("--initial-branch=*", "error: unknown option `initial-branch=main`");
    }
    script += &format!("exec '{}' \"$@\"\n", real.display());
    std::fs::create_dir_all(bin).unwrap();
    crate::git::write_program(&bin.join("git"), &script);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_gits_version() {
        let of = |text| Version::parse(text).map(|version| version.to_string());
        assert_eq!(of("git version 2.54.0 (Apple Git-157)\n").as_deref(), Some("2.54"));
        assert_eq!(of("git version 2.45.1.windows.1").as_deref(), Some("2.45.1"));
        assert_eq!(of("git version 2.34.1").as_deref(), Some("2.34.1"));
        assert_eq!(of("git version 2.38.0-rc1").as_deref(), Some("2.38"));
        assert_eq!(of("git version 2.39").as_deref(), Some("2.39"));
        assert_eq!(of("xcode-select: note: no developer tools were found"), None);
        assert!(Version(2, 9, 0) < SHARING && Version(3, 0, 0) > SHARING);
    }

    #[test]
    fn what_works_with_which_git() {
        for (git, history, share) in [
            (Git::Missing, false, false),
            (Git::Stub, false, false),
            (Git::Broken("no".into()), false, false),
            (Git::Old(Version(2, 25, 1)), false, false),
            (Git::Old(Version(2, 34, 1)), true, false),
            (Git::Fine(Version(2, 38, 0)), true, true),
        ] {
            assert_eq!((git.has_history(), git.can_share()), (history, share), "{git:?}");
            assert_eq!(git.problem().is_none(), share, "{git:?}");
        }
        assert_ne!(Git::Old(Version(2, 34, 1)).problem(), Git::Old(Version(2, 37, 0)).problem());
    }

    #[test]
    fn each_distro_gets_its_own_command() {
        let of = |text: &str| Distro::of(text);
        assert_eq!(
            of("NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\nVERSION_CODENAME=jammy\n"),
            Distro::Ubuntu { old: true }
        );
        assert_eq!(of("ID=ubuntu\nID_LIKE=debian\nVERSION_CODENAME=noble\n"), Distro::Ubuntu { old: false });
        let mint = "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\nVERSION_CODENAME=virginia\nUBUNTU_CODENAME=jammy\n";
        assert_eq!(of(mint), Distro::Ubuntu { old: true });
        assert_eq!(of("ID=debian\nVERSION_CODENAME=bookworm\n"), Distro::Apt);
        assert_eq!(of("ID=fedora\n"), Distro::Dnf);
        assert_eq!(of("ID=\"rocky\"\nID_LIKE=\"rhel centos fedora\"\n"), Distro::Dnf);
        assert_eq!(of("ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n"), Distro::Zypper);
        assert_eq!(of("ID=manjaro\nID_LIKE=arch\n"), Distro::Pacman);
        assert_eq!(of("ID=nixos\n"), Distro::NixOs);
        assert_eq!(of(""), Distro::Other);

        let command = |git: &Git, distro| git.help(&Platform::Linux(distro)).command;
        for (distro, wanted) in [
            (Distro::Apt, "sudo apt install git"),
            (Distro::Ubuntu { old: false }, "sudo apt install git"),
            (Distro::Ubuntu { old: true }, UBUNTU_PPA),
            (Distro::Dnf, "sudo dnf install git"),
            (Distro::Zypper, "sudo zypper install git"),
            (Distro::Pacman, "sudo pacman -S git"),
            (Distro::NixOs, "nix-env -iA nixos.git"),
        ] {
            assert_eq!(command(&Git::Missing, distro).as_deref(), Some(wanted), "{distro:?}");
        }
        let old = Git::Old(Version(2, 34, 1));
        assert_eq!(command(&old, Distro::Ubuntu { old: true }).as_deref(), Some(UBUNTU_PPA));
        assert_eq!(command(&Git::Missing, Distro::Other), None);
    }

    #[test]
    fn macos_and_windows_get_a_button() {
        let stub = Git::Stub.help(&Platform::Mac);
        assert_eq!((stub.act, stub.command), (Some(Act::AppleInstaller), None));
        let windows = Git::Missing.help(&Platform::Windows);
        assert!(matches!(windows.act, Some(Act::Open { url: WINDOWS_PAGE, .. })), "{windows:?}");
        assert_eq!(windows.command.as_deref(), Some("winget install --id Git.Git"));
        // Apple's installer has nothing to install when the tools are there.
        let old = Git::Old(Version(2, 32, 0)).help(&Platform::Mac);
        assert_ne!(old.act, Some(Act::AppleInstaller));
        let license = Git::Broken("You have not agreed to the Xcode license agreements.".into());
        assert_eq!(license.help(&Platform::Mac).command.as_deref(), Some("sudo xcodebuild -license accept"));
    }

    #[cfg(unix)]
    mod stand_ins {
        use super::super::*;
        use crate::git::write_program;

        #[test]
        fn finds_a_git_missing_old_or_fine_and_one_that_comes_later() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            std::fs::create_dir(&bin).unwrap();
            let _computer = StandIn::with_path(&bin);
            assert_eq!(check(), Git::Missing);
            assert!(!installed());
            assert!(not_started().contains("isn't installed"), "{}", not_started());
            assert!(crate::git::command().arg("--version").output().is_err(), "nothing is run");
            // A folder or a text named git isn't one.
            std::fs::write(bin.join("git"), "hello").unwrap();
            assert_eq!(check(), Git::Missing);

            let real = {
                let _own = StandIn::new(Machine { path: std::env::var_os("PATH"), ..Default::default() });
                check()
            };
            assert!(real.can_share(), "{real:?}");
            for (version, git) in [
                (Version(2, 34, 1), Git::Old(Version(2, 34, 1))),
                (Version(2, 37, 9), Git::Old(Version(2, 37, 9))),
                (Version(2, 38, 0), Git::Fine(Version(2, 38, 0))),
            ] {
                // `write_git` finds the real one on this process's PATH.
                std::fs::remove_file(bin.join("git")).ok();
                write_git(&bin, version);
                assert_eq!(check(), git);
            }
            assert!(check_sharing().is_ok());
        }

        #[test]
        fn a_git_that_fails_says_why() {
            let dir = tempfile::tempdir().unwrap();
            write_program(
                &dir.path().join("git"),
                "#!/bin/sh\necho 'You have not agreed to the license' >&2\nexit 69\n",
            );
            let _computer = StandIn::with_path(dir.path());
            assert_eq!(check(), Git::Broken("You have not agreed to the license".into()));
            assert!(check().told().contains("license"), "{}", check().told());
        }

        /// macOS's stand-in is told by `xcode-select -p`, and never run:
        /// not by the check, not by any git command.
        #[test]
        fn apples_stand_in_is_never_run() {
            let dir = tempfile::tempdir().unwrap();
            let (bin, tools, ran) = (dir.path().join("bin"), dir.path().join("tools"), dir.path().join("ran"));
            std::fs::create_dir_all(&bin).unwrap();
            let git = bin.join("git");
            write_program(&git, &format!("#!/bin/sh\ntouch '{}'\necho 'git version 2.50.1'\n", ran.display()));
            let select = bin.join("xcode-select");
            write_program(&select, "#!/bin/sh\necho 'error: unable to get active developer directory' >&2\nexit 2\n");
            let machine = Machine {
                path: Some(bin.clone().into()),
                apple: Some((git.clone(), select.clone())),
                places: vec![dir.path().join("brew/git")],
            };
            let _computer = StandIn::new(machine);
            assert_eq!(check(), Git::Stub);
            assert!(crate::history::History::open(&dir.path().join("set")).is_err());
            assert!(crate::git::command().arg("status").output().is_err());
            assert!(!ran.exists(), "Apple's installer would have opened");

            // It names a folder that is gone.
            write_program(&select, &format!("#!/bin/sh\necho '{}'\n", tools.display()));
            assert_eq!(check(), Git::Stub);
            assert!(!ran.exists());

            // Installed: found by the next check.
            std::fs::create_dir_all(tools.join("usr/bin")).unwrap();
            write_program(&tools.join("usr/bin/git"), "#!/bin/sh\n");
            assert_eq!(program(), Path::new("/git is not installed"), "known since the last check");
            assert_eq!(check(), Git::Fine(Version(2, 50, 1)));
            assert!(ran.exists());
            assert_eq!(program(), git);

            // Another git than Apple's is used where there is one.
            write_program(&select, "#!/bin/sh\nexit 2\n");
            std::fs::create_dir_all(dir.path().join("brew")).unwrap();
            write_program(&dir.path().join("brew/git"), "#!/bin/sh\necho 'git version 2.52.0'\n");
            assert_eq!(check(), Git::Fine(Version(2, 52, 0)));
        }
    }
}
