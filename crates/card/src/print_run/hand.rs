//! Hand edits of a generated print, one copy at a time: the Print Run
//! tab's Replace with…, Change art version, Remove, Add and drag to move.
//! A copy is found by [`CopyRef`]; a compact line (`4 counterspell`) is
//! first split into one line per copy ([`single`]), each keeping the art
//! it printed with.

use super::{CopyLine, Generated};

/// A copy in a generated print: its group, line and which copy of the
/// line (0 unless the line is compact).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyRef {
    pub group: usize,
    pub line: usize,
    pub copy: usize,
}

/// Splits the line `at` names into one line per copy, giving copy `k`
/// the art versions `arts[k]` (front, back) where known, and returns the
/// index of `at`'s copy's own line; `None` if there is no such copy.
pub fn single(generated: &mut Generated, at: CopyRef, arts: &[(Option<u32>, Option<u32>)]) -> Option<usize> {
    let group = generated.groups.get_mut(at.group)?;
    let line = group.cards.get(at.line)?.clone();
    if at.copy >= line.count as usize {
        return None;
    }
    if line.count == 1 {
        return Some(at.line);
    }
    let singles = (0..line.count as usize).map(|k| {
        let (art, back_art) = arts.get(k).copied().unwrap_or((line.art, line.back_art));
        CopyLine { art: art.or(line.art), back_art: back_art.or(line.back_art), ..line.single() }
    });
    group.cards.splice(at.line..=at.line, singles);
    Some(at.line + at.copy)
}

/// Takes the copy out; the line goes when it was its last copy.
pub fn remove(generated: &mut Generated, at: CopyRef) {
    let Some(line) = generated.groups.get_mut(at.group).and_then(|g| g.cards.get_mut(at.line)) else { return };
    if line.count > 1 {
        line.count -= 1;
    } else {
        generated.groups[at.group].cards.remove(at.line);
    }
}

/// Moves the single-copy line `from` (a group and line) so it comes just
/// before line `before` of group `to` (its length for the end), as a drop
/// on a card's left half does. Whether anything moved.
pub fn move_line(generated: &mut Generated, from: (usize, usize), to: (usize, usize)) -> bool {
    let (fg, fl) = from;
    let (tg, mut tl) = to;
    if fg >= generated.groups.len() || tg >= generated.groups.len() || fl >= generated.groups[fg].cards.len() {
        return false;
    }
    if fg == tg && (tl == fl || tl == fl + 1) {
        return false;
    }
    let line = generated.groups[fg].cards.remove(fl);
    if fg == tg && tl > fl {
        tl -= 1;
    }
    let cards = &mut generated.groups[tg].cards;
    cards.insert(tl.min(cards.len()), line);
    true
}

/// Moves the copy `from` to just before the copy `to` (or after it), both
/// split out of their lines first (with the art each printed, `from_arts`
/// and `to_arts`, as [`single`] takes). Whether anything moved.
pub fn move_copy(
    generated: &mut Generated,
    from: CopyRef,
    from_arts: &[(Option<u32>, Option<u32>)],
    to: CopyRef,
    to_arts: &[(Option<u32>, Option<u32>)],
    after: bool,
) -> bool {
    if from == to {
        return false;
    }
    // A move that changes nothing leaves the lines unsplit too.
    let before = generated.clone();
    let moved = move_split(generated, from, from_arts, to, to_arts, after);
    if !moved {
        *generated = before;
    }
    moved
}

fn move_split(
    generated: &mut Generated,
    from: CopyRef,
    from_arts: &[(Option<u32>, Option<u32>)],
    to: CopyRef,
    to_arts: &[(Option<u32>, Option<u32>)],
    after: bool,
) -> bool {
    let count = |g: &Generated, at: CopyRef| {
        g.groups.get(at.group).and_then(|g| g.cards.get(at.line)).map(|l| l.count as usize)
    };
    let (Some(from_count), Some(_)) = (count(generated, from), count(generated, to)) else { return false };
    let (fi, ti) = if (from.group, from.line) == (to.group, to.line) {
        let Some(fi) = single(generated, from, from_arts) else { return false };
        (fi, from.line + to.copy)
    } else if (from.group, from.line) > (to.group, to.line) {
        // The later line first, so the earlier one's index holds.
        let Some(fi) = single(generated, from, from_arts) else { return false };
        let to_count = count(generated, to).unwrap_or(1);
        let Some(ti) = single(generated, to, to_arts) else { return false };
        (if from.group == to.group { fi + to_count - 1 } else { fi }, ti)
    } else {
        let Some(ti) = single(generated, to, to_arts) else { return false };
        let Some(fi) = single(generated, from, from_arts) else { return false };
        (fi, if from.group == to.group { ti + from_count - 1 } else { ti })
    };
    move_line(generated, (from.group, fi), (to.group, if after { ti + 1 } else { ti }))
}

/// Moves the copy `from` (split out of its line first) to the end of group
/// `group`, after its cards and before its extras (an extra goes last), as
/// a drop on a booster's heading does. Whether anything moved.
pub fn move_copy_to_end(
    generated: &mut Generated,
    from: CopyRef,
    from_arts: &[(Option<u32>, Option<u32>)],
    group: usize,
) -> bool {
    if group >= generated.groups.len() {
        return false;
    }
    let before = generated.clone();
    let Some(fi) = single(generated, from, from_arts) else { return false };
    let extra = generated.groups[from.group].cards[fi].extra.is_some();
    let cards = &generated.groups[group].cards;
    let end = if extra {
        cards.len()
    } else {
        let is_extra = |(ix, line): &(usize, &CopyLine)| line.extra.is_some() && (group, *ix) != (from.group, fi);
        cards.iter().enumerate().find(is_extra).map_or(cards.len(), |(ix, _)| ix)
    };
    let moved = move_line(generated, (from.group, fi), (group, end));
    if !moved {
        *generated = before;
    }
    moved
}

/// Adds a copy of `card` to group `group`, after its cards and before its
/// extras.
pub fn add(generated: &mut Generated, group: usize, card: &str) {
    let Some(group) = generated.groups.get_mut(group) else { return };
    let at = group.cards.iter().position(|line| line.extra.is_some()).unwrap_or(group.cards.len());
    group.cards.insert(at, CopyLine::new(card));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print_run::Group;

    fn generated(groups: &[&[&str]]) -> Generated {
        Generated {
            recipe: "x".into(),
            edited: false,
            runs: Vec::new(),
            groups: groups
                .iter()
                .enumerate()
                .map(|(ix, lines)| Group {
                    label: format!("Booster {}", ix + 1),
                    cards: lines.iter().map(|l| CopyLine::parse(l).unwrap()).collect(),
                })
                .collect(),
        }
    }

    fn lines(generated: &Generated, group: usize) -> Vec<String> {
        generated.groups[group].cards.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_compact_line_splits_keeping_each_copys_art() {
        let mut g = generated(&[&["bolt", "3 elf", "ox"]]);
        let at = CopyRef { group: 0, line: 1, copy: 2 };
        assert_eq!(single(&mut g, at, &[(Some(1), None), (Some(2), None), (Some(1), None)]), Some(3));
        assert_eq!(lines(&g, 0), ["bolt", "elf v1", "elf v2", "elf v1", "ox"]);
        assert_eq!(single(&mut g, CopyRef { group: 0, line: 0, copy: 0 }, &[]), Some(0));
        assert_eq!(single(&mut g, CopyRef { group: 0, line: 0, copy: 1 }, &[]), None);
    }

    #[test]
    fn copies_move_between_boosters_and_go() {
        let mut g = generated(&[&["a", "b", "c"], &["d", "island +land"]]);
        assert!(move_line(&mut g, (0, 0), (0, 3)));
        assert_eq!(lines(&g, 0), ["b", "c", "a"]);
        assert!(!move_line(&mut g, (0, 1), (0, 2)));
        assert!(move_line(&mut g, (0, 2), (1, 0)));
        assert_eq!(
            (lines(&g, 0), lines(&g, 1)),
            (vec!["b".into(), "c".into()], vec!["a".into(), "d".into(), "island +land".into()])
        );
        add(&mut g, 1, "e");
        assert_eq!(lines(&g, 1), ["a", "d", "e", "island +land"]);
        remove(&mut g, CopyRef { group: 1, line: 0, copy: 0 });
        assert_eq!(lines(&g, 1), ["d", "e", "island +land"]);
        // Copies of compact lines move one at a time.
        let mut g = generated(&[&["2 a", "b"], &["c", "3 d"]]);
        let at = |group, line, copy| CopyRef { group, line, copy };
        assert!(move_copy(&mut g, at(1, 1, 2), &[], at(0, 0, 1), &[], false));
        assert_eq!(
            (lines(&g, 0), lines(&g, 1)),
            (vec!["a".into(), "d".into(), "a".into(), "b".into()], vec!["c".into(), "d".into(), "d".into()])
        );
        assert!(move_copy(&mut g, at(0, 0, 0), &[], at(0, 3, 0), &[], true));
        assert_eq!(lines(&g, 0), ["d", "a", "b", "a"]);
        let mut g = generated(&[&["3 x", "y"]]);
        let arts = [(Some(1), None), (Some(2), None), (Some(3), None)];
        assert!(move_copy(&mut g, at(0, 0, 0), &arts, at(0, 0, 2), &arts, true));
        assert_eq!(lines(&g, 0), ["x v2", "x v3", "x v1", "y"]);
        // Dropping a copy where it is changes nothing, not even the line.
        let mut g = generated(&[&["2 a", "b"]]);
        assert!(!move_copy(&mut g, at(0, 0, 0), &[], at(0, 0, 1), &[], false));
        assert_eq!(lines(&g, 0), ["2 a", "b"]);
        let mut compact = generated(&[&["2 bolt"]]);
        remove(&mut compact, CopyRef { group: 0, line: 0, copy: 1 });
        assert_eq!(lines(&compact, 0), ["bolt"]);
    }

    #[test]
    fn a_copy_dropped_on_a_booster_goes_to_its_end() {
        let at = |group, line, copy| CopyRef { group, line, copy };
        let mut g = generated(&[&["a", "2 b"], &["c", "island +land"]]);
        // Before the other booster's extras.
        assert!(move_copy_to_end(&mut g, at(0, 1, 1), &[(Some(1), None), (Some(2), None)], 1));
        assert_eq!(
            (lines(&g, 0), lines(&g, 1)),
            (vec!["a".into(), "b v1".into()], vec!["c".into(), "b v2".into(), "island +land".into()])
        );
        // Within its own booster.
        assert!(move_copy_to_end(&mut g, at(0, 0, 0), &[], 0));
        assert_eq!(lines(&g, 0), ["b v1", "a"]);
        // Already last: nothing moves, nothing splits.
        let mut g = generated(&[&["a", "2 b"]]);
        assert!(!move_copy_to_end(&mut g, at(0, 1, 1), &[], 0));
        assert_eq!(lines(&g, 0), ["a", "2 b"]);
        // An extra goes last; a group that isn't there moves nothing.
        let mut g = generated(&[&["island +land", "a"], &["b"]]);
        assert!(move_copy_to_end(&mut g, at(0, 0, 0), &[], 1));
        assert_eq!(lines(&g, 1), ["b", "island +land"]);
        assert!(!move_copy_to_end(&mut g, at(0, 0, 0), &[], 5));
    }
}
