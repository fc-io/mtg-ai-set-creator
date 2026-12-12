//! How Go to File ranks ([`super::finder`]), stricter than the command
//! palette's fuzzy match: a file counts only if the query (case and
//! diacritics folded, [`fuzzy::fold`]) is in one of its names, its path or
//! its text as typed, or picks out word starts ("gohe" and "giant hest"
//! find Giant of Hesterslid, "lcd" `lore/creature types/dragons.md`), as
//! Zed's file finder favours them. Best first: a name that is the query,
//! starts with it, has a word that starts with it, has it anywhere, has
//! it as initials across words; then the path; then a card's type line or
//! rules text. Letters scattered through a name
//! or path (j…a…t…t…e…n) count only when nothing matches better. An art
//! image of a card that matches comes right below the card. No GPUI here,
//! so it is tested on its own.

use crate::palette::{Ranked, fuzzy};

/// What a file is found by.
#[derive(Clone, Debug, Default)]
pub struct Target {
    /// What its row shows first, highlighted when it is what matched.
    pub label: String,
    /// Its other names: translations, other faces', its file name.
    pub aliases: Vec<String>,
    /// Its path in the set (`lore/creature types/dragons.md`).
    pub path: String,
    /// A card's type line and rules text.
    pub text: String,
    /// The card an art image belongs to, by its place in the list.
    pub parent: Option<usize>,
    /// Higher wins among equal matches: recent files, cards.
    pub boost: i32,
}

/// How well a file matched, best last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    Scattered,
    Text,
    Path,
    NameInitials,
    NameSubstring,
    NameWordPrefix,
    NamePrefix,
    NameExact,
}

/// A text folded, as characters, with where its words start.
#[derive(Clone, Debug, Default)]
struct Folded {
    chars: Vec<char>,
    text: String,
    /// Each word's (start, end) in `chars`.
    words: Vec<(usize, usize)>,
}

impl Folded {
    fn new(text: &str) -> Folded {
        let original: Vec<char> = text.chars().collect();
        let chars: Vec<char> = original.iter().map(|&c| fuzzy::fold(c)).collect();
        let mut words = Vec::new();
        let mut start = None;
        for (ix, &c) in original.iter().enumerate() {
            let camel = ix > 0 && original[ix - 1].is_lowercase() && c.is_uppercase();
            if (!c.is_alphanumeric() || camel)
                && let Some(s) = start.take()
            {
                words.push((s, ix));
            }
            if c.is_alphanumeric() && start.is_none() {
                start = Some(ix);
            }
        }
        if let Some(s) = start {
            words.push((s, original.len()));
        }
        Folded { text: chars.iter().collect(), chars, words }
    }

    /// Where `query` is in it, in chars.
    fn find(&self, query: &Query) -> Option<usize> {
        let at = self.text.find(&query.text)?;
        Some(self.text[..at].chars().count())
    }

    /// Where `query` is in it at the start of a word, in chars.
    fn find_at_word(&self, query: &Query) -> Option<usize> {
        self.text
            .match_indices(&query.text)
            .map(|(at, _)| self.text[..at].chars().count())
            .find(|at| self.words.iter().any(|(start, _)| start == at))
    }

    /// The positions of the query's letters if each of its words is made
    /// of the starts of words here, in order (words may be skipped).
    fn word_starts(&self, query: &Query) -> Option<Vec<usize>> {
        let mut failed = std::collections::HashSet::new();
        self.word_starts_from(query, 0, 0, &mut failed)
    }

    fn word_starts_from(
        &self,
        query: &Query,
        qi: usize,
        wi: usize,
        failed: &mut std::collections::HashSet<(usize, usize)>,
    ) -> Option<Vec<usize>> {
        if failed.contains(&(qi, wi)) {
            return None;
        }
        let q = &query.letters;
        for w in wi..self.words.len() {
            let (start, end) = self.words[w];
            // The longest piece of the query this word starts with, no
            // piece running into the query's next word.
            let mut k = 0;
            while qi + k < q.len()
                && start + k < end
                && self.chars[start + k] == q[qi + k]
                && (k == 0 || !query.breaks.contains(&(qi + k)))
            {
                k += 1;
            }
            for k in (1..=k).rev() {
                let here = (start..start + k).collect::<Vec<_>>();
                if qi + k == q.len() {
                    return Some(here);
                }
                if let Some(rest) = self.word_starts_from(query, qi + k, w + 1, failed) {
                    return Some(here.into_iter().chain(rest).collect());
                }
            }
        }
        failed.insert((qi, wi));
        None
    }
}

/// The query folded: as typed (words one space apart), and its letters
/// with where each word after the first starts.
struct Query {
    text: String,
    letters: Vec<char>,
    breaks: Vec<usize>,
}

impl Query {
    fn new(query: &str) -> Query {
        let words: Vec<String> = query.split_whitespace().map(fuzzy::folded).collect();
        let mut letters = Vec::new();
        let mut breaks = Vec::new();
        for word in &words {
            if !letters.is_empty() {
                breaks.push(letters.len());
            }
            letters.extend(word.chars());
        }
        Query { text: words.join(" "), letters, breaks }
    }
}

struct Prepared {
    /// The label first, then the aliases.
    names: Vec<Folded>,
    path: Folded,
    text: String,
    parent: Option<usize>,
    boost: i32,
    len: usize,
}

/// Go to File's files, ready to rank.
pub struct FinderIndex {
    files: Vec<Prepared>,
    /// Each file's art images, by their places.
    children: Vec<Vec<usize>>,
}

/// One file's match: how, a score within the tier, the label's positions.
struct Hit {
    tier: Tier,
    score: i32,
    positions: Vec<usize>,
}

impl FinderIndex {
    pub fn new(targets: Vec<Target>) -> FinderIndex {
        let mut children = vec![Vec::new(); targets.len()];
        for (ix, target) in targets.iter().enumerate() {
            if let Some(parent) = target.parent.filter(|&p| p < targets.len() && p != ix) {
                children[parent].push(ix);
            }
        }
        let files = targets
            .into_iter()
            .map(|target| Prepared {
                len: target.label.chars().count(),
                names: std::iter::once(&target.label).chain(&target.aliases).map(|name| Folded::new(name)).collect(),
                path: Folded::new(&target.path),
                text: fuzzy::folded(&target.text),
                parent: target.parent,
                boost: target.boost,
            })
            .collect();
        FinderIndex { files, children }
    }

    /// The files that match `query`, best first (every file, in order,
    /// for an empty one).
    pub fn rank(&self, query: &str) -> Vec<Ranked> {
        let query = Query::new(query);
        if query.letters.is_empty() {
            return (0..self.files.len()).map(|index| Ranked { index, score: 0, positions: Vec::new() }).collect();
        }
        let mut hits: Vec<Option<Hit>> = self.files.iter().map(|file| strict(file, &query)).collect();
        if hits.iter().all(Option::is_none) {
            hits = self.files.iter().map(|file| scattered(file, &query)).collect();
        }
        // An art image under its card, when the card matched.
        let under_card = |ix: usize| self.files[ix].parent.is_some_and(|parent| hits[parent].is_some());
        let mut top: Vec<(usize, &Hit)> = hits
            .iter()
            .enumerate()
            .filter(|(ix, _)| !under_card(*ix))
            .filter_map(|(ix, hit)| Some((ix, hit.as_ref()?)))
            .collect();
        top.sort_by(|a, b| (b.1.tier, b.1.score).cmp(&(a.1.tier, a.1.score)).then(a.0.cmp(&b.0)));
        let mut ranked = Vec::new();
        for (index, hit) in top {
            let score = hit.tier as i32 * 100_000 + hit.score;
            ranked.push(Ranked { index, score, positions: hit.positions.clone() });
            if hits[index].is_some() {
                for &child in &self.children[index] {
                    let positions = hits[child].as_ref().map(|hit| hit.positions.clone()).unwrap_or_default();
                    ranked.push(Ranked { index: child, score, positions });
                }
            }
        }
        ranked
    }
}

/// Within a tier: recent files and cards, then shorter labels.
fn tie_score(file: &Prepared) -> i32 {
    file.boost * 1_000 + 200 - file.len.min(200) as i32
}

fn strict(file: &Prepared, query: &Query) -> Option<Hit> {
    let mut best: Option<Hit> = None;
    let mut take = |tier: Tier, positions: Vec<usize>| {
        if best.as_ref().is_none_or(|hit| tier > hit.tier) {
            best = Some(Hit { tier, score: tie_score(file), positions });
        }
    };
    let span = |start: usize| (start..start + query.text.chars().count()).collect::<Vec<_>>();
    for (ix, name) in file.names.iter().enumerate() {
        // Only the label's letters are highlighted.
        let shown = |positions: Vec<usize>| if ix == 0 { positions } else { Vec::new() };
        if name.text == query.text {
            take(Tier::NameExact, shown(span(0)));
        } else if name.text.starts_with(&query.text) {
            take(Tier::NamePrefix, shown(span(0)));
        } else if let Some(at) = name.find_at_word(query) {
            take(Tier::NameWordPrefix, shown(span(at)));
        } else if let Some(at) = name.find(query) {
            take(Tier::NameSubstring, shown(span(at)));
        } else if let Some(positions) = name.word_starts(query) {
            // Initials across words only when it isn't in the name unbroken.
            take(Tier::NameInitials, shown(positions));
        }
    }
    if file.path.find(query).is_some() || file.path.word_starts(query).is_some() {
        take(Tier::Path, Vec::new());
    }
    if file.text.contains(&query.text) {
        take(Tier::Text, Vec::new());
    }
    best
}

fn scattered(file: &Prepared, query: &Query) -> Option<Hit> {
    let label = fuzzy::fuzzy_match(&query.text, &file.names[0].text);
    let others = file.names[1..].iter().chain([&file.path]);
    let other = others.filter_map(|name| fuzzy::fuzzy_match(&query.text, &name.text)).map(|m| m.score).max();
    let (score, positions) = match (label, other) {
        (Some(m), other) if other.is_none_or(|other| m.score >= other) => (m.score, m.positions),
        (_, Some(score)) => (score, Vec::new()),
        _ => return None,
    };
    Some(Hit { tier: Tier::Scattered, score: score + file.boost * 1_000, positions })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(label: &str, path: &str) -> Target {
        Target { label: label.into(), path: path.into(), ..Default::default() }
    }

    fn labels(targets: &[Target], query: &str) -> Vec<String> {
        let index = FinderIndex::new(targets.to_vec());
        index.rank(query).into_iter().map(|row| targets[row.index].label.clone()).collect()
    }

    fn giant_and_others() -> Vec<Target> {
        vec![
            Target {
                label: "Jätten i Hesterslid".into(),
                aliases: vec!["Giant of Hesterslid".into(), "giant.toml".into()],
                path: "card/giant.toml".into(),
                text: "Creature — Giant".into(),
                boost: 4,
                ..Default::default()
            },
            Target { parent: Some(0), ..file("giant_of_hesterslid.png", "card art/giant_of_hesterslid.png") },
            file("jade_battlement.png", "card art/jade_battlement.png"),
            file("Dragons of the Spire", "lore/creature types/dragons.md"),
            file("bushi_tenderfoot.jpg", "card art/bushi_tenderfoot.jpg"),
        ]
    }

    #[test]
    fn a_name_as_typed_leaves_out_scattered_letters_and_keeps_the_cards_art() {
        let targets = giant_and_others();
        assert_eq!(labels(&targets, "jatten"), ["Jätten i Hesterslid", "giant_of_hesterslid.png"]);
        assert_eq!(labels(&targets, "Giant of Hesterslid")[..2], ["Jätten i Hesterslid", "giant_of_hesterslid.png"]);
    }

    #[test]
    fn word_starts_find_names_and_paths() {
        let targets = giant_and_others();
        assert_eq!(labels(&targets, "gohe")[0], "Jätten i Hesterslid");
        assert_eq!(labels(&targets, "giant hest")[0], "Jätten i Hesterslid");
        assert_eq!(labels(&targets, "lcd"), ["Dragons of the Spire"]);
        assert_eq!(labels(&targets, "dots"), ["Dragons of the Spire"]);
        // No word starts j-b-t: letters scattered, as nothing is closer.
        assert_eq!(labels(&targets, "jbt"), ["jade_battlement.png"]);
    }

    #[test]
    fn scattered_letters_only_when_nothing_matches_better() {
        let targets = giant_and_others();
        // j…a…t…t…e…n in jade_battlement, and nothing better.
        let targets = &targets[2..];
        assert_eq!(labels(targets, "jatten"), ["jade_battlement.png"]);
    }

    #[test]
    fn names_before_paths_before_text() {
        let targets = [
            file("ideas.md", "notes/bolt/ideas.md"),
            Target { text: "Instant. Deals 3 damage, like a bolt.".into(), ..file("Shock", "card/shock.toml") },
            file("Lightning Bolt", "card/lightning_bolt.toml"),
            file("Bolt", "card/bolt.toml"),
            file("Boltwork", "card/boltwork.toml"),
        ];
        assert_eq!(labels(&targets, "bolt"), ["Bolt", "Boltwork", "Lightning Bolt", "ideas.md", "Shock"]);
        // Rules text only as typed.
        assert!(!labels(&targets, "dmg").contains(&"Shock".to_string()));
    }

    #[test]
    fn exact_then_prefix_then_word_starts_then_substring() {
        let targets = [
            file("Stormbreath", "a"),
            file("Brainstorm", "b"),
            file("Storm Crow", "c"),
            file("Storm", "d"),
            file("Sudden Torment", "e"),
            file("Eye of the Storm", "f"),
        ];
        // "storm": exact, prefix (shorter first), a word's start, unbroken
        // anywhere, then initials across words (S-torm).
        assert_eq!(
            labels(&targets, "storm"),
            ["Storm", "Storm Crow", "Stormbreath", "Eye of the Storm", "Brainstorm", "Sudden Torment"]
        );
        assert_eq!(
            labels(&targets, "st"),
            ["Storm", "Storm Crow", "Stormbreath", "Eye of the Storm", "Brainstorm", "Sudden Torment"]
        );
    }

    #[test]
    fn recent_files_win_ties_and_an_empty_query_keeps_the_order() {
        let mut targets = vec![file("Storm Crow", "a"), file("Storm Crown", "b")];
        assert_eq!(labels(&targets, "storm"), ["Storm Crow", "Storm Crown"]);
        targets[1].boost = 8;
        assert_eq!(labels(&targets, "storm"), ["Storm Crown", "Storm Crow"]);
        assert_eq!(labels(&targets, ""), ["Storm Crow", "Storm Crown"]);
    }

    #[test]
    fn the_labels_matched_letters_are_highlighted() {
        let index = FinderIndex::new(vec![file("Giant of Hesterslid", "x")]);
        assert_eq!(index.rank("gohe")[0].positions, [0, 6, 9, 10]);
        assert_eq!(index.rank("hester")[0].positions, [9, 10, 11, 12, 13, 14]);
    }
}
