//! Fuzzy matching for the pickers, after Zed's and fzf's: the query's
//! characters must appear in order, and of every way they can, the best
//! scoring is taken, so "dup" finds the D-u-p of "Card: Duplicate", not
//! the "d" of "Card". Matches at word starts and runs of consecutive
//! characters score up; gaps and long texts score down. Case and spaces in
//! the query are ignored, and so are diacritics ([`fold`]: "jatten" finds
//! "Jätten"). No GPUI here, so it is tested on its own.

/// One character matched.
const MATCH: i32 = 16;
/// The character starts a word: the text's start, or after a space,
/// punctuation or a lowercase letter followed by an uppercase one.
const WORD_START: i32 = 24;
/// The text's first character.
const FIRST: i32 = 16;
/// The character follows the one matched before it.
const CONSECUTIVE: i32 = 20;
/// Each character skipped between two matches.
const GAP: i32 = 3;
/// The first gap, before the first match, costs this much per character.
const LEADING_GAP: i32 = 1;

/// A match: its score (higher is better) and the matched characters'
/// indices in the text (in `char`s), for highlighting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub score: i32,
    pub positions: Vec<usize>,
}

fn is_word_start(text: &[char], ix: usize) -> bool {
    if ix == 0 {
        return true;
    }
    let previous = text[ix - 1];
    !previous.is_alphanumeric() || (previous.is_lowercase() && text[ix].is_uppercase())
}

/// `c` lowercased and without its diacritics (ä → a, Å → a, ø → o, é → e,
/// ș → s), one character for one, so indices stay aligned: the set's own
/// table ([`card::fold::fold_letter`]), so the pickers fold every letter
/// file names do.
pub fn fold(c: char) -> char {
    card::fold::fold_letter(c.to_lowercase().next().unwrap_or(c))
}

/// `text` folded ([`fold`]), for comparing names whole.
pub fn folded(text: &str) -> String {
    text.chars().map(fold).collect()
}

/// How well `query` matches `text`, or `None` if it doesn't. An empty
/// query matches everything with a score of 0.
pub fn fuzzy_match(query: &str, text: &str) -> Option<Match> {
    let query: Vec<char> = query.chars().filter(|c| !c.is_whitespace()).map(fold).collect();
    if query.is_empty() {
        return Some(Match { score: 0, positions: Vec::new() });
    }
    let original: Vec<char> = text.chars().collect();
    // Folding char by char keeps indices aligned with `original`.
    let lower: Vec<char> = original.iter().map(|&c| fold(c)).collect();
    let (q, t) = (query.len(), lower.len());
    if q > t {
        return None;
    }
    // A cheap check first: is the query a subsequence at all?
    let mut qi = 0;
    for &c in &lower {
        if qi < q && c == query[qi] {
            qi += 1;
        }
    }
    if qi < q {
        return None;
    }
    let bonus: Vec<i32> = (0..t)
        .map(|j| MATCH + if is_word_start(&original, j) { WORD_START } else { 0 } + if j == 0 { FIRST } else { 0 })
        .collect();
    // best[i][j]: the best score with query[i] matched at text[j]; `from`
    // remembers where query[i - 1] was, to recover the positions.
    const NONE: i32 = i32::MIN / 2;
    let mut best = vec![NONE; q * t];
    let mut from = vec![usize::MAX; q * t];
    for j in 0..t {
        if lower[j] == query[0] {
            best[j] = bonus[j] - LEADING_GAP * j as i32;
        }
    }
    for i in 1..q {
        // The best `best[i - 1][k] + GAP * k` over k < j - 1, for a gap.
        let mut running = NONE;
        let mut running_k = usize::MAX;
        for j in i..t {
            if j >= 2 {
                let k = j - 2;
                let candidate = best[(i - 1) * t + k];
                if candidate > NONE && candidate + GAP * k as i32 > running {
                    running = candidate + GAP * k as i32;
                    running_k = k;
                }
            }
            if lower[j] != query[i] {
                continue;
            }
            let adjacent = best[(i - 1) * t + j - 1];
            let after_gap = if running > NONE { running - GAP * (j as i32 - 1) } else { NONE };
            let (score, k) = if adjacent > NONE && adjacent + CONSECUTIVE >= after_gap {
                (adjacent + CONSECUTIVE, j - 1)
            } else if after_gap > NONE {
                (after_gap, running_k)
            } else {
                continue;
            };
            best[i * t + j] = score + bonus[j];
            from[i * t + j] = k;
        }
    }
    let last = (q - 1) * t;
    let (mut j, score) = (0..t)
        .filter(|&j| best[last + j] > NONE)
        .map(|j| (j, best[last + j]))
        .max_by_key(|&(j, score)| (score, std::cmp::Reverse(j)))?;
    let mut positions = vec![0; q];
    for i in (0..q).rev() {
        positions[i] = j;
        if i > 0 {
            j = from[i * t + j];
        }
    }
    // Shorter texts win ties: "Zoom In" over "Zoom In On Everything".
    let score = score - (t as i32 - positions[q - 1] as i32 - 1).min(40) / 4;
    Some(Match { score, positions })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(query: &str, text: &str) -> i32 {
        fuzzy_match(query, text).map_or(i32::MIN, |m| m.score)
    }

    /// The texts in the order `query` ranks them, those that match.
    fn ranked<'a>(query: &str, texts: &[&'a str]) -> Vec<&'a str> {
        let mut matched: Vec<(i32, &str)> =
            texts.iter().filter_map(|text| Some((fuzzy_match(query, text)?.score, *text))).collect();
        matched.sort_by_key(|&(score, _)| std::cmp::Reverse(score));
        matched.into_iter().map(|(_, text)| text).collect()
    }

    #[test]
    fn matches_subsequences_ignoring_case_and_spaces() {
        assert!(fuzzy_match("zi", "View: Zoom In").is_some());
        assert!(fuzzy_match("ZOOM in", "View: Zoom In").is_some());
        assert!(fuzzy_match("zx", "View: Zoom In").is_none());
        assert!(fuzzy_match("in zoom", "View: Zoom In").is_none());
        assert_eq!(fuzzy_match("", "anything"), Some(Match { score: 0, positions: vec![] }));
        assert_eq!(fuzzy_match("abc", "ab"), None);
    }

    #[test]
    fn finds_the_best_alignment_not_the_first() {
        let m = fuzzy_match("dup", "Card: Duplicate").unwrap();
        assert_eq!(m.positions, vec![6, 7, 8]);
        let m = fuzzy_match("ft", "Agent: Write flavor text").unwrap();
        // The F of "flavor" and the T of "text": both word starts.
        assert_eq!(m.positions, vec![13, 20]);
    }

    #[test]
    fn word_starts_and_runs_rank_first() {
        assert_eq!(
            ranked("zi", &["Set: Print Sizing", "View: Zoom In", "View: Zoom Out"]),
            ["View: Zoom In", "Set: Print Sizing"]
        );
        assert_eq!(
            ranked("print", &["Set: Open Print Run (Preview)", "Set: Print…", "Card: Export as PNG"]),
            ["Set: Print…", "Set: Open Print Run (Preview)"]
        );
        assert!(score("sa", "Serra Angel") > score("sa", "Sol Ring Sacrifice"));
        assert!(score("sam", "Sample Set") > score("sam", "Some Arcane Magic"));
    }

    #[test]
    fn camel_case_and_punctuation_are_word_starts() {
        assert!(score("nm", "Niv-Mizzet") > score("nm", "Ninefold Mirror Gate"));
        assert!(score("tc", "ToggleCardView") > score("tc", "Totally Cool"));
    }

    #[test]
    fn shorter_texts_win_ties() {
        assert!(score("zoom in", "View: Zoom In") > score("zoom in", "View: Zoom In Further Than Before"));
    }

    #[test]
    fn diacritics_and_case_fold() {
        assert!(fuzzy_match("jatten i hesterslid", "Jätten i Hesterslid").is_some());
        assert!(fuzzy_match("JÄTTEN", "jatten").is_some());
        assert!(fuzzy_match("fargstark", "Färgstark").is_some());
        assert!(fuzzy_match("angsmoss", "Ängsmossa").is_some());
        assert_eq!(fuzzy_match("ang", "Ängel").unwrap().positions, [0, 1, 2]);
        // Every letter the set's file names fold.
        assert!(fuzzy_match("bucuresti", "București").is_some());
        assert!(fuzzy_match("tirgu mures", "Țîrgu Mureş").is_some());
        assert!(fuzzy_match("dogu", "Doğu").is_some());
    }

    #[test]
    fn word_starts_beat_scattered_letters() {
        let score = |query, text| fuzzy_match(query, text).unwrap().score;
        assert!(score("sam", "Sample Set") > score("sam", "Some Arcane Magic"));
        assert!(fuzzy_match("ss", "Second Set").is_some());
        assert!(fuzzy_match("xyz", "Second Set").is_none());
    }

    #[test]
    fn positions_are_char_indices() {
        let m = fuzzy_match("éc", "Æther Éclair").unwrap();
        assert_eq!(m.positions, vec![6, 7]);
    }
}
