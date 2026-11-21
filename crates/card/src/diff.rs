//! Line diffs of two texts, for the History view: each line of the old
//! and the new text as kept, removed or added (`similar`'s Myers diff),
//! and the changed stretches with a few lines of context around them.

use similar::{ChangeTag, TextDiff};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Same,
    Removed,
    Added,
    /// Unchanged lines left out between two changed stretches.
    Gap,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: LineKind,
    /// Without its line break; for a gap, how many lines it stands for.
    pub text: String,
    /// The line's number in the old text (1-based), if it is in it.
    pub old: Option<usize>,
    /// The line's number in the new text, if it is in it.
    pub new: Option<usize>,
}

/// Every line of `old` and `new`, in order, as kept, removed or added.
pub fn lines(old: &str, new: &str) -> Vec<DiffLine> {
    TextDiff::from_lines(old, new)
        .iter_all_changes()
        .map(|change| DiffLine {
            kind: match change.tag() {
                ChangeTag::Equal => LineKind::Same,
                ChangeTag::Delete => LineKind::Removed,
                ChangeTag::Insert => LineKind::Added,
            },
            text: change.value().trim_end_matches(['\n', '\r']).to_string(),
            old: change.old_index().map(|ix| ix + 1),
            new: change.new_index().map(|ix| ix + 1),
        })
        .collect()
}

/// [`lines`] with the unchanged stretches more than `context` lines from a
/// change folded into one [`LineKind::Gap`] line ("… 12 unchanged lines").
/// Empty when the texts are the same.
pub fn hunks(old: &str, new: &str, context: usize) -> Vec<DiffLine> {
    let all = lines(old, new);
    let changed: Vec<usize> = all
        .iter()
        .enumerate()
        .filter(|(_, line)| line.kind != LineKind::Same)
        .map(|(ix, _)| ix)
        .collect();
    if changed.is_empty() {
        return Vec::new();
    }
    let near = |ix: usize| changed.iter().any(|&c| c.abs_diff(ix) <= context);
    let mut out = Vec::new();
    let mut skipped = 0;
    for (ix, line) in all.into_iter().enumerate() {
        if line.kind == LineKind::Same && !near(ix) {
            skipped += 1;
            continue;
        }
        if skipped > 0 {
            out.push(gap(skipped));
            skipped = 0;
        }
        out.push(line);
    }
    if skipped > 0 {
        out.push(gap(skipped));
    }
    out
}

fn gap(count: usize) -> DiffLine {
    let text = if count == 1 { "1 unchanged line".into() } else { format!("{count} unchanged lines") };
    DiffLine { kind: LineKind::Gap, text, old: None, new: None }
}

/// How many lines were added and removed.
pub fn counts(lines: &[DiffLine]) -> (usize, usize) {
    let count = |kind| lines.iter().filter(|line| line.kind == kind).count();
    (count(LineKind::Added), count(LineKind::Removed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diffs_lines() {
        let old = "name = \"A\"\nrules = \"Flying\"\npower = 2\n";
        let new = "name = \"A\"\nrules = \"Vigilance\"\npower = 2\n";
        let diff = lines(old, new);
        let kinds: Vec<(LineKind, &str)> = diff.iter().map(|line| (line.kind, line.text.as_str())).collect();
        assert_eq!(
            kinds,
            [
                (LineKind::Same, "name = \"A\""),
                (LineKind::Removed, "rules = \"Flying\""),
                (LineKind::Added, "rules = \"Vigilance\""),
                (LineKind::Same, "power = 2"),
            ]
        );
        assert_eq!(counts(&lines(old, new)), (1, 1));
    }

    #[test]
    fn folds_far_unchanged_lines() {
        let old: String = (1..=20).map(|n| format!("line {n}\n")).collect();
        let new = old.replace("line 10\n", "line ten\n");
        let hunks = hunks(&old, &new, 2);
        let texts: Vec<&str> = hunks.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(
            texts,
            ["7 unchanged lines", "line 8", "line 9", "line 10", "line ten", "line 11", "line 12", "8 unchanged lines"]
        );
        assert_eq!(hunks[3].old, Some(10));
        assert_eq!(hunks[4].new, Some(10));
        assert!(super::hunks(&old, &old, 2).is_empty());
    }
}
