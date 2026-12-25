//! Running git the one way both a set's history (`.mtg/`,
//! [`crate::history`]) and its shared repository (`.git`, `crates/sync`)
//! do: apart from the person's own git setup, and its errors with git's
//! message.

use std::process::{Command, Output};

/// A `git` command that reads no system or global config and no index
/// or pathspec settings from the environment, and runs no hooks, signs
/// nothing, keeps line endings as written and writes paths unquoted.
/// Callers add the repository and what else they need.
pub fn command() -> Command {
    let mut command = crate::platform::command("git");
    command.env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", "/dev/null").env_remove("GIT_INDEX_FILE");
    // Pathspecs as the app writes them (`:(exclude,literal)…`, `card::app_dir`).
    for name in ["GIT_LITERAL_PATHSPECS", "GIT_GLOB_PATHSPECS", "GIT_NOGLOB_PATHSPECS", "GIT_ICASE_PATHSPECS"] {
        command.env_remove(name);
    }
    command.args([
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "commit.gpgSign=false",
        "-c",
        "core.autocrlf=false",
        "-c",
        "core.quotePath=false",
    ]);
    command
}

/// `output`'s stdout, or an error with its stderr: `git <what> failed: …`.
pub fn check(output: Output, what: &str) -> anyhow::Result<String> {
    if !output.status.success() {
        anyhow::bail!("git {what} failed: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_apart_from_the_persons_git_setup() {
        let dir = tempfile::tempdir().unwrap();
        let get = |key: &str| {
            let output = command().current_dir(dir.path()).args(["config", "--get", key]).output().unwrap();
            check(output, "config").unwrap().trim().to_string()
        };
        assert_eq!(get("core.hooksPath"), "/dev/null");
        assert_eq!(get("core.quotePath"), "false");
        assert_eq!(get("commit.gpgSign"), "false");
        let failed = command().current_dir(dir.path()).args(["log"]).output().unwrap();
        let err = check(failed, "log").unwrap_err().to_string();
        assert!(err.starts_with("git log failed: ") && err.len() > "git log failed: ".len(), "{err}");
    }
}
