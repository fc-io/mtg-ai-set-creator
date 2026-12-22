//! `git status --porcelain -z` read into entries, for the set's history
//! and its sync: each entry is `XY path`, and a rename or copy (`R` or `C`
//! in either column) is followed by a second entry with the old name and
//! no status. Paths are unquoted with `-z`, and may be any UTF-8.

/// One changed file: its two-letter status (`" M"`, `"??"`, `"R "`) and
/// path, and for a rename or copy the path it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub status: String,
    pub path: String,
    pub from: Option<String>,
}

/// The entries of `out`, the output of `git status --porcelain -z`.
pub fn parse(out: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut parts = out.split('\0').filter(|part| !part.is_empty());
    while let Some(part) = parts.next() {
        // "XY path": the status is ASCII, so byte 3 is a char boundary.
        let (Some(status), Some(path)) = (part.get(..2), part.get(3..)) else { continue };
        let from = status.contains(['R', 'C']).then(|| parts.next().map(String::from)).flatten();
        entries.push(Entry { status: status.to_string(), path: path.to_string(), from });
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_changes_renames_and_any_letters() {
        let out = " M card/a.toml\0?? card/åsa.toml\0R  card/ny.toml\0Äär.toml\0 D set.toml\0";
        let entries = parse(out);
        let paths: Vec<(&str, &str, Option<&str>)> =
            entries.iter().map(|e| (e.status.as_str(), e.path.as_str(), e.from.as_deref())).collect();
        assert_eq!(
            paths,
            [
                (" M", "card/a.toml", None),
                ("??", "card/åsa.toml", None),
                ("R ", "card/ny.toml", Some("Äär.toml")),
                (" D", "set.toml", None),
            ]
        );
        assert!(parse("").is_empty());
    }
}
