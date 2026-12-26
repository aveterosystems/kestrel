//! Dragging a gap to give one side more room, and putting it back.

use crate::layout::{Frame, Gap, Layout, Panel, Rect, Side};

impl Layout {
    /// The layout after a gap has been pulled by this much since `frame` was drawn.
    pub(crate) fn resized(&self, gap: Gap, frame: &Frame, dx: f32, dy: f32) -> Self {
        let mut l = self.clone();
        match gap {
            Gap::Split => {
                let [a, b] = frame.panes;
                let d = if self.stack { dy / (a.h + b.h) } else { dx / (a.w + b.w) };
                if d.is_finite() {
                    l.split = (self.split + if self.swap { -d } else { d }).clamp(0.15, 0.85);
                }
            }
            Gap::Side(side) => {
                let i = side as usize;
                let (lo, hi) = [(190., 460.), (230., 520.), (110., frame.window.1 * 0.65)][i];
                let start = if self.off[i] { 0. } else { self.size[i] };
                let v = start + [dx, -dx, -dy][i];
                // Pushed well past its smallest size a side closes, and pulled back it opens.
                if side != Side::Bottom && !self.groups(side).is_empty() {
                    l.off[i] = v < lo * 0.55;
                }
                if !l.off[i] {
                    l.size[i] = v.clamp(lo, hi.max(lo));
                }
            }
            Gap::Panel(p) => {
                let side = self.side_of(p);
                let long = |r: Rect| if side == Side::Bottom { r.w } else { r.h };
                let open: Vec<(Panel, f32)> = self
                    .fronts(side)
                    .into_iter()
                    .filter(|q| !self.folded().contains(q))
                    .filter_map(|q| Some((q, long(frame.panel(q)?))))
                    .collect();
                let Some(i) = open.iter().position(|(q, _)| *q == p).filter(|i| *i > 0) else {
                    return l;
                };
                let ((up, a), (_, b)) = (open[i - 1], open[i]);
                let d = if side == Side::Bottom { dx } else { dy };
                let (lo, hi) = ((130. - a).min(0.), (b - 130.).max(0.));
                let d = d.clamp(lo, hi);
                l.grow = open.into_iter().collect();
                l.grow.insert(up, a + d);
                l.grow.insert(p, b - d);
            }
        }
        l
    }

    /// A double-click on a gap puts it back.
    pub(crate) fn reset(&mut self, gap: Gap) {
        match gap {
            Gap::Split => self.split = 0.5,
            Gap::Panel(_) => self.grow.clear(),
            Gap::Side(s) => {
                self.size[s as usize] = Self::default().size[s as usize];
                self.off[s as usize] = false;
            }
        }
    }
}
