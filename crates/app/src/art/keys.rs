//! API keys for the art backends: from the environment, else from
//! `~/.config/mtg-ai-set-creator/keys.env`. An app started from Finder or
//! the Dock doesn't get what `~/.zshrc` exports, so a key set only there
//! is unseen; the keys file works however the app is started. Its lines are
//! `NAME=value` (`export` and quotes allowed, `#` comments). Values are
//! never logged.

use std::path::PathBuf;

/// The keys file.
pub fn keys_file() -> Option<PathBuf> {
    std::env::var_os("MTG_KEYS_FILE").map(PathBuf::from).or_else(|| {
        std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join(".config/mtg-ai-set-creator/keys.env"))
    })
}

/// The value of `name`, if it is set and not empty.
pub fn get(name: &str) -> Option<String> {
    if let Some(value) = std::env::var(name).ok().filter(|value| !value.trim().is_empty()) {
        return Some(value.trim().to_string());
    }
    let text = std::fs::read_to_string(keys_file()?).ok()?;
    parse(&text, name)
}

fn parse(text: &str, name: &str) -> Option<String> {
    text.lines().rev().find_map(|line| {
        let line = line.trim();
        let line = line.strip_prefix("export ").unwrap_or(line);
        let (key, value) = line.split_once('=')?;
        if key.trim() != name || line.starts_with('#') {
            return None;
        }
        let value = value.trim().trim_matches(|c| c == '"' || c == '\'').trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_key_lines() {
        let text = "# keys\nexport OPENAI_API_KEY=\"sk-test\"\nFAL_KEY = abc:def\nEMPTY=\n#FAL_KEY=old\n";
        assert_eq!(parse(text, "OPENAI_API_KEY").as_deref(), Some("sk-test"));
        assert_eq!(parse(text, "FAL_KEY").as_deref(), Some("abc:def"));
        assert_eq!(parse(text, "EMPTY"), None);
        assert_eq!(parse(text, "MISSING"), None);
    }
}
