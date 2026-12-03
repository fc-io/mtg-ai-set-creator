//! The outline of a layout's frame, the hole in its border: the frame
//! box with its corners (`frame_corners`), joined to its tab where it has
//! one (`frame_tab`, the text box standing on the border below the frame,
//! where the frame's bottom corners curve in to meet it, as on printed
//! M15 cards).

use resvg::tiny_skia::{Path, PathBuilder};

use crate::layout::Layout;

/// A circular arc round (`cx`, `cy`) from angle `a0` to `a1` (radians,
/// clockwise on screen from the x axis), in cubic pieces of at most a
/// quarter turn, from the point the path is at.
fn arc(p: &mut PathBuilder, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) {
    if r <= 0. || (a1 - a0).abs() < 1e-4 {
        return;
    }
    let n = ((a1 - a0).abs() / std::f32::consts::FRAC_PI_2).ceil().max(1.) as usize;
    let step = (a1 - a0) / n as f32;
    let k = 4. / 3. * (step / 4.).tan() * r;
    for i in 0..n {
        let (s, e) = (a0 + step * i as f32, a0 + step * (i + 1) as f32);
        let (sx, sy) = (cx + r * s.cos(), cy + r * s.sin());
        let (ex, ey) = (cx + r * e.cos(), cy + r * e.sin());
        p.cubic_to(sx - k * s.sin(), sy + k * s.cos(), ex + k * e.sin(), ey - k * e.cos(), ex, ey);
    }
}

/// The frame's outline (the hole in the layout's border).
pub fn frame_outline(layout: &Layout) -> Path {
    use std::f32::consts::{FRAC_PI_2, PI};
    let f = layout.frame;
    let [tl, tr, br, bl] = layout.corners().map(|r| r.min(f.w / 2.).min(f.h / 2.).max(0.));
    let (x0, y0, x1, y1) = (f.x, f.y, f.right(), f.bottom());
    let mut p = PathBuilder::new();
    p.move_to(x0 + tl, y0);
    p.line_to(x1 - tr, y0);
    arc(&mut p, x1 - tr, y0 + tr, tr, -FRAC_PI_2, 0.);
    p.line_to(x1, y1 - br);
    let tab = layout.frame_tab.filter(|t| t.bottom() > y1 && t.x > x0 && t.right() < x1);
    match tab {
        Some(t) => {
            // Down the right corner to the tab's right edge, round the
            // tab, and up to the left corner.
            let (cx, cy) = (x1 - br, y1 - br);
            if t.right() >= cx && br > 0. {
                let a = ((t.right() - cx) / br).clamp(-1., 1.).acos();
                arc(&mut p, cx, cy, br, 0., a);
            } else {
                arc(&mut p, cx, cy, br, 0., FRAC_PI_2);
                p.line_to(t.right(), y1);
            }
            p.line_to(t.right(), t.bottom());
            p.line_to(t.x, t.bottom());
            let (cx, cy) = (x0 + bl, y1 - bl);
            if t.x <= cx && bl > 0. {
                let b = ((t.x - cx) / bl).clamp(-1., 1.).acos();
                p.line_to(t.x, cy + bl * b.sin());
                arc(&mut p, cx, cy, bl, b, PI);
            } else {
                p.line_to(t.x, y1);
                p.line_to(x0 + bl, y1);
                arc(&mut p, cx, cy, bl, FRAC_PI_2, PI);
            }
        }
        None => {
            arc(&mut p, x1 - br, y1 - br, br, 0., FRAC_PI_2);
            p.line_to(x0 + bl, y1);
            arc(&mut p, x0 + bl, y1 - bl, bl, FRAC_PI_2, PI);
        }
    }
    p.line_to(x0, y0 + tl);
    arc(&mut p, x0 + tl, y0 + tl, tl, PI, PI + FRAC_PI_2);
    p.close();
    p.finish().expect("a frame outline is a path")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Box2;

    #[test]
    fn the_tab_hangs_below_the_frame() {
        let mut layout = Layout::m15().clone();
        layout.frame = Box2 { x: 30., y: 30., w: 684., h: 900. };
        layout.frame_corners = Some([12., 12., 58., 58.]);
        layout.frame_tab = Some(Box2 { x: 49., y: 640., w: 646., h: 324. });
        let b = frame_outline(&layout).bounds();
        assert!((b.left() - 30.).abs() < 0.5 && (b.right() - 714.).abs() < 0.5, "{b:?}");
        assert!((b.bottom() - 964.).abs() < 0.5, "{b:?}");
    }
}
