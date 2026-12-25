//! The panel the drawings sit in, with the toolbar as its head, so it reads as one of the panels beside it.

use gpui::{Corners, Div, Pixels, Styled, px};

use crate::{layout::Rect, widgets::place, workspace::Workspace};

impl Workspace {
    /// Where the middle panel is drawn: the toolbar and the drawings below it.
    fn middle(&self) -> Rect {
        let drawn = &self.sliding.drawn;
        let bottom = drawn.panes.iter().chain(&drawn.feet).map(Rect::bottom);
        let bottom = bottom.fold(drawn.bar.bottom(), f32::max);
        Rect {
            h: bottom - drawn.bar.y,
            ..drawn.bar
        }
    }

    /// The ground of the middle panel, under the drawings.
    pub(crate) fn middle_back(&self) -> Div {
        place(self.middle())
            .rounded(px(self.corner_radius()))
            .bg(self.theme.panel)
    }

    /// The edge of the middle panel, over the drawings, as other panels have.
    pub(crate) fn middle_edge(&self) -> Div {
        place(self.middle())
            .rounded(px(self.corner_radius()))
            .shadow(self.theme.edge())
    }

    /// The corners of a drawing: round only where it meets a corner of the middle panel.
    pub(crate) fn pane_corners(&self, pane: usize) -> Corners<Pixels> {
        self.strip_corners(self.sliding.drawn.panes[pane])
    }

    /// The corners of a strip or a drawing at `rect` that meet a lower corner of the middle panel get its rounding.
    pub(crate) fn strip_corners(&self, rect: Rect) -> Corners<Pixels> {
        corners_within(self.middle(), rect, self.corner_radius())
    }
}

/// The corners of `pane` that meet a lower corner of `middle` get its rounding. The top is under the head.
fn corners_within(middle: Rect, pane: Rect, radius: f32) -> Corners<Pixels> {
    let near = |a: f32, b: f32| (a - b).abs() < 1.;
    let low = near(pane.bottom(), middle.bottom());
    let round = |yes: bool| px(if yes { radius } else { 0. });
    Corners {
        top_left: px(0.),
        top_right: px(0.),
        bottom_left: round(low && near(pane.x, middle.x)),
        bottom_right: round(low && near(pane.right(), middle.right())),
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::corners_within;
    use crate::layout::Rect;

    #[test]
    fn only_the_lower_outer_corners_of_drawings_are_round() {
        let middle = Rect::new(0., 0., 201., 100.);
        let alone = corners_within(middle, Rect::new(0., 36., 201., 64.), 10.);
        assert_eq!(
            (alone.bottom_left, alone.bottom_right, alone.top_left),
            (px(10.), px(10.), px(0.))
        );
        let left = corners_within(middle, Rect::new(0., 36., 100., 64.), 10.);
        let right = corners_within(middle, Rect::new(101., 36., 100., 64.), 10.);
        assert_eq!((left.bottom_left, left.bottom_right), (px(10.), px(0.)));
        assert_eq!((right.bottom_left, right.bottom_right), (px(0.), px(10.)));
        // One above the other: the upper one meets no corner.
        let upper = corners_within(middle, Rect::new(0., 36., 201., 30.), 10.);
        assert_eq!((upper.bottom_left, upper.bottom_right), (px(0.), px(0.)));
    }
}
