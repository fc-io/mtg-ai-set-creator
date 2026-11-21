//! The tree of split panes in the centre, as Zed's `PaneGroup` (and
//! forska's, which this follows): splitting along an axis that matches the
//! parent's adds a sibling; splitting across it nests a new axis. Removing
//! a pane collapses an axis left with one member into that member. The
//! members of an axis share its length by flex values (they sum to the
//! member count), which the dividers between them change.
//!
//! This is the model, with no window: [`super::panes`] draws it and keeps
//! it in `session.toml` ([`LayoutNode`]).

use gpui_kit::Axis;
use serde::{Deserialize, Serialize};

use super::pane::PaneId;

/// A pane's narrowest and lowest, in points, when a divider is dragged.
pub const MIN_PANE_WIDTH: f32 = 160.;
pub const MIN_PANE_HEIGHT: f32 = 120.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitDirection {
    Up,
    Down,
    Left,
    Right,
}

impl SplitDirection {
    pub fn axis(self) -> Axis {
        match self {
            Self::Up | Self::Down => Axis::Vertical,
            Self::Left | Self::Right => Axis::Horizontal,
        }
    }

    /// Whether the new pane goes after the existing one along the axis.
    pub fn increasing(self) -> bool {
        matches!(self, Self::Down | Self::Right)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Member {
    Pane(PaneId),
    Axis(PaneAxis),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PaneAxis {
    pub axis: Axis,
    pub members: Vec<Member>,
    pub flexes: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PaneGroup {
    pub root: Member,
}

/// A rectangle in the centre, its sides from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnitRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl UnitRect {
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

impl PaneGroup {
    pub fn new(pane: PaneId) -> Self {
        Self { root: Member::Pane(pane) }
    }

    /// Puts `new` next to `old` in `direction`; next to the first pane if
    /// `old` isn't in the group.
    pub fn split(&mut self, old: PaneId, new: PaneId, direction: SplitDirection) {
        let old = if self.panes().contains(&old) { old } else { self.first_pane() };
        self.root.split(old, new, direction);
    }

    /// Takes `pane` out. False when it is the only pane, which stays.
    pub fn remove(&mut self, pane: PaneId) -> bool {
        match &mut self.root {
            Member::Pane(_) => false,
            Member::Axis(axis) => match axis.remove(pane) {
                Some(Some(last)) => {
                    self.root = last;
                    true
                }
                Some(None) => true,
                None => false,
            },
        }
    }

    /// The panes, left to right and top to bottom.
    pub fn panes(&self) -> Vec<PaneId> {
        let mut panes = Vec::new();
        self.root.collect(&mut panes);
        panes
    }

    pub fn first_pane(&self) -> PaneId {
        self.panes()[0]
    }

    /// Where each pane is, by the flexes.
    pub fn rects(&self) -> Vec<(PaneId, UnitRect)> {
        let mut rects = Vec::new();
        self.root.layout(UnitRect { x: 0., y: 0., w: 1., h: 1. }, &mut rects);
        rects
    }

    /// The pane just past `active`'s edge in `direction`, level with its
    /// centre (as Zed's `find_pane_in_direction`).
    pub fn neighbour(&self, active: PaneId, direction: SplitDirection) -> Option<PaneId> {
        let rects = self.rects();
        let (_, rect) = rects.iter().find(|(id, _)| *id == active)?;
        let (cx, cy) = (rect.x + rect.w / 2., rect.y + rect.h / 2.);
        let step = 0.001;
        let (x, y) = match direction {
            SplitDirection::Left => (rect.x - step, cy),
            SplitDirection::Right => (rect.x + rect.w + step, cy),
            SplitDirection::Up => (cx, rect.y - step),
            SplitDirection::Down => (cx, rect.y + rect.h + step),
        };
        rects.iter().find(|(_, rect)| rect.contains(x, y)).map(|(id, _)| *id)
    }

    /// The axis at `path` (member indices from the root).
    pub fn axis_at_mut(&mut self, path: &[usize]) -> Option<&mut PaneAxis> {
        let mut member = &mut self.root;
        for &ix in path {
            match member {
                Member::Axis(axis) => member = axis.members.get_mut(ix)?,
                Member::Pane(_) => return None,
            }
        }
        match member {
            Member::Axis(axis) => Some(axis),
            Member::Pane(_) => None,
        }
    }
}

impl Member {
    fn new_axis(old: PaneId, new: PaneId, direction: SplitDirection) -> Self {
        let members = if direction.increasing() {
            vec![Member::Pane(old), Member::Pane(new)]
        } else {
            vec![Member::Pane(new), Member::Pane(old)]
        };
        Member::Axis(PaneAxis::new(direction.axis(), members))
    }

    fn split(&mut self, old: PaneId, new: PaneId, direction: SplitDirection) -> bool {
        match self {
            Member::Pane(pane) if *pane == old => {
                *self = Member::new_axis(old, new, direction);
                true
            }
            Member::Pane(_) => false,
            Member::Axis(axis) => {
                for ix in 0..axis.members.len() {
                    match &mut axis.members[ix] {
                        Member::Pane(pane) if *pane == old && direction.axis() == axis.axis => {
                            let at = if direction.increasing() { ix + 1 } else { ix };
                            axis.members.insert(at, Member::Pane(new));
                            axis.reset_flexes();
                            return true;
                        }
                        member => {
                            if member.split(old, new, direction) {
                                return true;
                            }
                        }
                    }
                }
                false
            }
        }
    }

    fn collect(&self, panes: &mut Vec<PaneId>) {
        match self {
            Member::Pane(pane) => panes.push(*pane),
            Member::Axis(axis) => axis.members.iter().for_each(|member| member.collect(panes)),
        }
    }

    fn layout(&self, rect: UnitRect, out: &mut Vec<(PaneId, UnitRect)>) {
        match self {
            Member::Pane(pane) => out.push((*pane, rect)),
            Member::Axis(axis) => {
                let total: f32 = axis.flexes.iter().sum::<f32>().max(f32::EPSILON);
                let mut offset = 0.;
                for (member, flex) in axis.members.iter().zip(&axis.flexes) {
                    let share = flex / total;
                    let child = match axis.axis {
                        Axis::Horizontal => {
                            UnitRect { x: rect.x + rect.w * offset, y: rect.y, w: rect.w * share, h: rect.h }
                        }
                        Axis::Vertical => {
                            UnitRect { x: rect.x, y: rect.y + rect.h * offset, w: rect.w, h: rect.h * share }
                        }
                    };
                    offset += share;
                    member.layout(child, out);
                }
            }
        }
    }
}

impl PaneAxis {
    pub fn new(axis: Axis, members: Vec<Member>) -> Self {
        let flexes = vec![1.; members.len()];
        Self { axis, members, flexes }
    }

    fn reset_flexes(&mut self) {
        self.flexes = vec![1.; self.members.len()];
    }

    /// None if the pane isn't in this axis, else the member the axis
    /// collapses into, if it has one left.
    fn remove(&mut self, pane: PaneId) -> Option<Option<Member>> {
        let mut found = false;
        let mut remove_ix = None;
        for (ix, member) in self.members.iter_mut().enumerate() {
            match member {
                Member::Axis(axis) => {
                    if let Some(collapsed) = axis.remove(pane) {
                        if let Some(collapsed) = collapsed {
                            *member = collapsed;
                        }
                        found = true;
                        break;
                    }
                }
                Member::Pane(candidate) if *candidate == pane => {
                    found = true;
                    remove_ix = Some(ix);
                    break;
                }
                Member::Pane(_) => {}
            }
        }
        if !found {
            return None;
        }
        if let Some(ix) = remove_ix {
            self.members.remove(ix);
            self.reset_flexes();
        }
        if self.members.len() == 1 { Some(self.members.pop()) } else { Some(None) }
    }

    /// Moves the divider after member `ix` to `cursor`, points from the
    /// axis's start, in an axis `length` points long. As in Zed (and
    /// forska), the neighbour shrinks to the minimum and then the divider
    /// pushes on, shrinking the members beyond it in turn, nearest first.
    pub fn resize(&mut self, ix: usize, cursor: f32, length: f32) {
        let min_size = match self.axis {
            Axis::Horizontal => MIN_PANE_WIDTH,
            Axis::Vertical => MIN_PANE_HEIGHT,
        };
        let len = self.flexes.len();
        let total_flex = len as f32;
        if length <= 0. || ix + 1 >= len {
            return;
        }
        let mut sizes: Vec<f32> = self.flexes.iter().map(|flex| length * flex / total_flex).collect();
        let divider: f32 = sizes[..=ix].iter().sum();
        let delta = cursor - divider;
        let (growing, shrinking): (usize, Vec<usize>) =
            if delta > 0. { (ix, (ix + 1..len).collect()) } else { (ix + 1, (0..=ix).rev().collect()) };
        let mut wanted = delta.abs();
        let mut moved = 0.;
        for member in shrinking {
            let taken = (sizes[member] - min_size).max(0.).min(wanted);
            sizes[member] -= taken;
            moved += taken;
            wanted -= taken;
            if wanted <= 0. {
                break;
            }
        }
        sizes[growing] += moved;
        for (flex, size) in self.flexes.iter_mut().zip(sizes) {
            *flex = size / length * total_flex;
        }
    }

    /// Every member an equal share again (a double-click on a divider).
    pub fn equalize(&mut self) {
        self.reset_flexes();
    }
}

/// The layout as `session.toml` keeps it: a pane (its index in the
/// session's `panes`) or an axis of members.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LayoutNode {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane: Option<usize>,
    /// "row" (side by side) or "column" (one over the other).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flexes: Vec<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<LayoutNode>,
}

impl PaneGroup {
    /// The layout to keep, naming each pane by its place in `order`.
    pub fn to_layout(&self, order: &[PaneId]) -> LayoutNode {
        fn node(member: &Member, order: &[PaneId]) -> LayoutNode {
            match member {
                Member::Pane(pane) => {
                    LayoutNode { pane: Some(order.iter().position(|p| p == pane).unwrap_or(0)), ..Default::default() }
                }
                Member::Axis(axis) => LayoutNode {
                    pane: None,
                    axis: Some(if axis.axis == Axis::Horizontal { "row" } else { "column" }.into()),
                    flexes: axis.flexes.iter().map(|flex| (flex * 1000.).round() / 1000.).collect(),
                    members: axis.members.iter().map(|member| node(member, order)).collect(),
                },
            }
        }
        node(&self.root, order)
    }

    /// The group a kept layout describes, with `ids[i]` for pane `i`;
    /// panes it names that aren't there (None, or past the end) and axes
    /// left empty drop out. None if nothing is left.
    pub fn from_layout(layout: &LayoutNode, ids: &[Option<PaneId>]) -> Option<PaneGroup> {
        fn member(node: &LayoutNode, ids: &[Option<PaneId>], seen: &mut Vec<PaneId>) -> Option<Member> {
            if let Some(ix) = node.pane {
                let id = (*ids.get(ix)?)?;
                if seen.contains(&id) {
                    return None;
                }
                seen.push(id);
                return Some(Member::Pane(id));
            }
            let axis = match node.axis.as_deref() {
                Some("column") => Axis::Vertical,
                _ => Axis::Horizontal,
            };
            let kept: Vec<(Member, f32)> = node
                .members
                .iter()
                .enumerate()
                .filter_map(|(ix, child)| {
                    let flex = node.flexes.get(ix).copied().filter(|flex| *flex > 0.).unwrap_or(1.);
                    Some((member(child, ids, seen)?, flex))
                })
                .collect();
            match kept.len() {
                0 => None,
                1 => kept.into_iter().next().map(|(member, _)| member),
                len => {
                    let (members, flexes): (Vec<Member>, Vec<f32>) = kept.into_iter().unzip();
                    // Scaled to sum to the member count.
                    let sum: f32 = flexes.iter().sum();
                    let flexes = flexes.iter().map(|flex| flex / sum * len as f32).collect();
                    Some(Member::Axis(PaneAxis { axis, members, flexes }))
                }
            }
        }
        let mut seen = Vec::new();
        let root = member(layout, ids, &mut seen)?;
        Some(PaneGroup { root })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: PaneId = PaneId(0);
    const B: PaneId = PaneId(1);
    const C: PaneId = PaneId(2);
    const D: PaneId = PaneId(3);

    #[test]
    fn splits_add_siblings_or_nest_and_removing_collapses() {
        let mut group = PaneGroup::new(A);
        group.split(A, B, SplitDirection::Right);
        assert_eq!(group.panes(), [A, B]);
        // The same axis: a sibling, before A for Left.
        group.split(A, C, SplitDirection::Left);
        assert_eq!(group.panes(), [C, A, B]);
        let Member::Axis(axis) = &group.root else { panic!() };
        assert_eq!((axis.axis, axis.flexes.len()), (Axis::Horizontal, 3));
        // Across it: B becomes a column of B over D.
        group.split(B, D, SplitDirection::Down);
        assert_eq!(group.panes(), [C, A, B, D]);
        assert_eq!(group.neighbour(D, SplitDirection::Up), Some(B));
        assert_eq!(group.neighbour(B, SplitDirection::Left), Some(A));
        assert_eq!(group.neighbour(A, SplitDirection::Right).map(|id| id == B || id == D), Some(true));
        assert_eq!(group.neighbour(C, SplitDirection::Left), None);
        // Removing D collapses B's column back into B.
        assert!(group.remove(D));
        let Member::Axis(axis) = &group.root else { panic!() };
        assert!(axis.members.iter().all(|member| matches!(member, Member::Pane(_))));
        assert!(group.remove(C) && group.remove(A));
        assert_eq!(group.root, Member::Pane(B));
        assert!(!group.remove(B));
    }

    #[test]
    fn dividers_resize_down_to_the_minimum() {
        let mut axis = PaneAxis::new(Axis::Horizontal, vec![Member::Pane(A), Member::Pane(B)]);
        // 1000 points: the divider from 500 to 700.
        axis.resize(0, 700., 1000.);
        assert!((axis.flexes[0] - 1.4).abs() < 1e-4 && (axis.flexes[1] - 0.6).abs() < 1e-4, "{:?}", axis.flexes);
        // Past the end: B keeps its minimum.
        axis.resize(0, 990., 1000.);
        assert!((axis.flexes[1] * 500. - MIN_PANE_WIDTH).abs() < 0.01, "{:?}", axis.flexes);
        axis.equalize();
        assert_eq!(axis.flexes, [1., 1.]);
    }

    #[test]
    fn layout_round_trips_and_drops_missing_panes() {
        let mut group = PaneGroup::new(A);
        group.split(A, B, SplitDirection::Right);
        group.split(B, C, SplitDirection::Down);
        if let Some(axis) = group.axis_at_mut(&[]) {
            axis.resize(0, 600., 1000.);
        }
        let order = group.panes();
        let layout = group.to_layout(&order);
        let text = toml::to_string(&layout).unwrap();
        let back: LayoutNode = toml::from_str(&text).unwrap();
        let ids: Vec<Option<PaneId>> = order.iter().copied().map(Some).collect();
        let restored = PaneGroup::from_layout(&back, &ids).unwrap();
        assert_eq!(restored.panes(), group.panes());
        let flexes = |group: &PaneGroup| match &group.root {
            Member::Axis(axis) => axis.flexes.clone(),
            Member::Pane(_) => vec![],
        };
        assert!(flexes(&restored).iter().zip(flexes(&group)).all(|(a, b)| (a - b).abs() < 0.01));
        // Only two panes came back: C's column collapses into B.
        let restored = PaneGroup::from_layout(&back, &[Some(A), Some(B), None]).unwrap();
        assert_eq!(restored.panes(), [A, B]);
        let Member::Axis(axis) = &restored.root else { panic!() };
        assert!(matches!(axis.members[1], Member::Pane(id) if id == B));
        assert_eq!(PaneGroup::from_layout(&back, &[]), None);
        // Pane B gone: C takes the column alone.
        let restored = PaneGroup::from_layout(&back, &[Some(A), None, Some(C)]).unwrap();
        assert_eq!(restored.panes(), [A, C]);
    }
}
