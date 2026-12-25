//! The subcommands' arguments (`docs/cli.md`): flags with a value,
//! switches and numbers taken out of the list wherever they are, the rest
//! the positional arguments. One way for every subcommand, so a flag
//! missing its value, or followed by another flag instead, is an error,
//! and so is a flag the subcommand doesn't know.

use std::ops::RangeInclusive;
use std::str::FromStr;

use anyhow::bail;

/// The set folder a subcommand works in, as given (and as it uses it):
/// the app's from here on, whatever its `set.toml` is, so nothing is
/// written through a link out of it nobody allowed ([`card::links::opened`]).
pub fn set_dir(given: &str) -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(given);
    card::links::opened(&dir);
    dir
}

/// The arguments after a subcommand's name, as yet untaken.
pub struct Args(Vec<String>);

impl Args {
    pub fn new(args: &[String]) -> Self {
        Args(args.to_vec())
    }

    /// `--name value`, taken out; an error when no value follows (or
    /// another flag does).
    pub fn value(&mut self, name: &str) -> anyhow::Result<Option<String>> {
        let Some(at) = self.0.iter().position(|arg| arg == name) else { return Ok(None) };
        match self.0.get(at + 1) {
            Some(value) if !value.starts_with("--") => {
                let value = value.clone();
                self.0.drain(at..at + 2);
                Ok(Some(value))
            }
            _ => bail!("{name} takes a value"),
        }
    }

    /// The switch `name`, taken out: whether it was there.
    pub fn switch(&mut self, name: &str) -> bool {
        let before = self.0.len();
        self.0.retain(|arg| arg != name);
        self.0.len() != before
    }

    /// `--name n` with `n` in `range`, taken out; else the error `what`.
    pub fn number<T: FromStr + PartialOrd>(
        &mut self,
        name: &str,
        range: RangeInclusive<T>,
        what: impl FnOnce() -> String,
    ) -> anyhow::Result<Option<T>> {
        let Some(at) = self.0.iter().position(|arg| arg == name) else { return Ok(None) };
        let n = self.0.get(at + 1).and_then(|n| n.parse::<T>().ok()).filter(|n| range.contains(n));
        let Some(n) = n else { bail!("{}", what()) };
        self.0.drain(at..at + 2);
        Ok(Some(n))
    }

    /// What is left: the positional arguments, or an error naming a flag
    /// nothing took.
    pub fn positional(self) -> anyhow::Result<Vec<String>> {
        if let Some(flag) = self.0.iter().find(|arg| arg.starts_with("--")) {
            bail!("unknown flag {flag}");
        }
        Ok(self.0)
    }
}

/// Ends the process with `name: <error>` and code 1 when `result` failed.
pub fn exit_on_error(name: &str, result: anyhow::Result<()>) {
    if let Err(err) = result {
        eprintln!("{name}: {err:#}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::Args;

    fn args(list: &[&str]) -> Args {
        Args::new(&list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn takes_flags_anywhere_and_leaves_the_positional_ones() {
        let mut a = args(&["set", "--seed", "7", "--dry-run", "name", "--sheets", "2"]);
        assert_eq!(a.value("--seed").unwrap().as_deref(), Some("7"));
        assert!(a.switch("--dry-run"));
        assert!(!a.switch("--fill"));
        assert_eq!(a.number("--sheets", 1..=10u32, || "bad".into()).unwrap(), Some(2));
        assert_eq!(a.value("--kind").unwrap(), None);
        assert_eq!(a.positional().unwrap(), ["set", "name"]);
    }

    #[test]
    fn a_missing_value_or_an_unknown_flag_is_an_error() {
        let err = |result: anyhow::Result<Option<String>>| result.unwrap_err().to_string();
        assert_eq!(err(args(&["--seed"]).value("--seed")), "--seed takes a value");
        assert_eq!(err(args(&["--seed", "--sheets", "2"]).value("--seed")), "--seed takes a value");
        let n = args(&["--sheets", "0"]).number("--sheets", 1..=10u32, || "--sheets is 1 to 10".into());
        assert_eq!(n.unwrap_err().to_string(), "--sheets is 1 to 10");
        let n = args(&["--sheets"]).number("--sheets", 1..=10u32, || "--sheets is 1 to 10".into());
        assert_eq!(n.unwrap_err().to_string(), "--sheets is 1 to 10");
        assert_eq!(args(&["a", "--what", "b"]).positional().unwrap_err().to_string(), "unknown flag --what");
    }
}
