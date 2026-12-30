//! Panels that come out from behind the buttons of their side when they open, and go back there when they close. What
//! is beside them gives way at the same pace, so nothing ever lies over anything else.

use crate::{
    layout::{Panel, Rect, Side},
    workspace::motion::DrawnPlaces,
};

/// A panel where it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DrawnPanel {
    pub panel: Panel,
    pub tabs: Vec<Panel>,
    /// What shows of it.
    pub shown: Rect,
    /// How wide and high it is laid out. Half way out it is larger than what shows, so its lines don't break anew in
    /// every picture.
    pub size: (f32, f32),
}

impl DrawnPanel {
    pub(super) fn whole((panel, tabs, shown): &(Panel, Vec<Panel>, Rect)) -> Self {
        Self {
            panel: *panel,
            tabs: tabs.clone(),
            shown: *shown,
            size: (shown.w, shown.h),
        }
    }

    pub(crate) fn is_whole(&self) -> bool {
        self.size == (self.shown.w, self.shown.h)
    }

    /// Part of the way to another place. One that is half way out goes on coming out.
    pub(super) fn mixed(&self, to: &Self, k: f32) -> Self {
        let shown = between(&self.shown, &to.shown, k);
        let size = if self.is_whole() { (shown.w, shown.h) } else { to.size };
        Self {
            shown,
            size,
            ..to.clone()
        }
    }
}

/// Part of the way between two places. A place that is shut can be as much as a gap less than nothing.
pub(super) fn between(from: &Rect, to: &Rect, k: f32) -> Rect {
    let r = from.mix(to, k);
    Rect::new(r.x, r.y, r.w.max(0.), r.h.max(0.))
}

/// Where a panel that is open in one arrangement is shut in another that does not have it: at the edge if its side has
/// nothing else, and otherwise between its neighbours. Has room in it if others were there instead of the panel.
pub(super) fn shut_place(panel: &DrawnPanel, open: &DrawnPlaces, shut: &DrawnPlaces, gap: f32) -> Rect {
    let (r, side) = (panel.shown, side_of(&panel.shown, &open.bar));
    let there: Vec<&DrawnPanel> = shut
        .panels
        .iter()
        .filter(|p| side_of(&p.shown, &shut.bar) == side)
        .collect();
    if there.is_empty() {
        // From the toolbar and not from the panel, as the buttons of the side can come and go with it.
        return match side {
            Side::Left => Rect::new(shut.bar.x, r.y, -gap, r.h),
            Side::Right => Rect::new(shut.bar.right() + gap, r.y, -gap, r.h),
            Side::Bottom => Rect::new(r.x, r.bottom() + gap, r.w, -gap),
        };
    }
    let place = |p: &DrawnPanel| there.iter().find(|q| q.panel == p.panel).map(|q| q.shown);
    let here: Vec<&DrawnPanel> = open
        .panels
        .iter()
        .filter(|p| side_of(&p.shown, &open.bar) == side)
        .collect();
    let at = here.iter().position(|p| p.panel == panel.panel).unwrap_or(0);
    let before = here[..at].iter().rev().find_map(|p| place(p));
    let after = here.iter().skip(at + 1).find_map(|p| place(p));
    let all = there.iter().map(|p| p.shown);
    if side == Side::Bottom {
        let from = before.map_or_else(|| all.clone().fold(f32::MAX, |x, q| x.min(q.x)), |q| q.right() + gap);
        let to = after.map_or_else(|| all.clone().fold(0., |x: f32, q| x.max(q.right())), |q| q.x - gap);
        Rect::new(from, r.y, to - from, r.h)
    } else {
        let from = before.map_or_else(|| all.clone().fold(f32::MAX, |y, q| y.min(q.y)), |q| q.bottom() + gap);
        let to = after.map_or_else(|| all.clone().fold(0., |y: f32, q| y.max(q.bottom())), |q| q.y - gap);
        Rect::new(r.x, from, r.w, to - from)
    }
}

/// The side a place is on, by the toolbar between the left and the right.
pub(super) fn side_of(place: &Rect, bar: &Rect) -> Side {
    if place.right() <= bar.x + 0.5 {
        Side::Left
    } else if place.x >= bar.right() - 0.5 {
        Side::Right
    } else {
        Side::Bottom
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{
        Layout,
        Panel::{self, *},
        Panes, built_in,
    };

    const GAP: f32 = 6.;

    fn places(layout: &Layout) -> DrawnPlaces {
        let frame = layout.arrange((1480., 872.), Panes::Second);
        DrawnPlaces {
            panels: frame.panels.iter().map(DrawnPanel::whole).collect(),
            bar: frame.bar,
            panes: frame.panes,
            ..Default::default()
        }
    }

    fn shut(panel: Panel, open: &Layout, shut: &Layout) -> Rect {
        let (open, shut) = (places(open), places(shut));
        let panel = open.panels.iter().find(|p| p.panel == panel).expect("it is open");
        shut_place(panel, &open, &shut, GAP)
    }

    fn open_only(panels: &[Panel]) -> Layout {
        let mut layout = built_in("Two sides");
        Panel::ALL.into_iter().for_each(|p| layout.close(p));
        panels.iter().for_each(|p| layout.show(*p, true));
        layout
    }

    #[test]
    fn a_panel_alone_on_its_side_comes_out_as_far_as_the_drawing_gives_way() {
        for panel in [Browse, Props, Tables] {
            let (none, one) = (open_only(&[]), open_only(&[panel]));
            let from = shut(panel, &one, &none);
            let (before, after) = (places(&none), places(&one));
            for k in [0.1, 0.4, 0.9] {
                let shown = between(&from, &after.panels[0].shown, k);
                let drawing = before.panes[1].mix(&after.panes[1], k);
                let gap = match panel {
                    Browse => drawing.x - shown.right(),
                    Props => shown.x - drawing.right(),
                    _ => shown.y - drawing.bottom(),
                };
                assert!(
                    (gap - GAP).abs() < 0.01 || shown.w * shown.h == 0.,
                    "{panel:?} at {k}: {gap}"
                );
            }
        }
    }

    #[test]
    fn a_panel_comes_out_between_its_neighbours_and_crossfades_with_one_it_replaces() {
        let (two, three) = (open_only(&[Props, Versions]), open_only(&[Props, History, Versions]));
        let (from, was) = (shut(History, &three, &two), places(&two));
        assert_eq!((from.y, from.h), (was.panels[0].shown.bottom() + GAP, -GAP));
        // At the end of the side it comes up from the end.
        let from = shut(Versions, &three, &open_only(&[Props, History]));
        assert_eq!((from.bottom(), from.h), (842., -GAP));
        // The place of the one that goes is that of the one that comes.
        let other = open_only(&[Props, History]);
        let place = |l: &Layout, i: usize| places(l).panels[i].shown;
        let is_same =
            |a: Rect, b: Rect| (a.y - b.y).abs() < 0.01 && (a.h - b.h).abs() < 0.01 && (a.x, a.w) == (b.x, b.w);
        assert!(is_same(shut(History, &other, &two), place(&two, 1)));
        assert!(is_same(shut(Versions, &two, &other), place(&other, 1)));
    }

    #[test]
    fn one_turned_back_half_way_goes_on_from_there() {
        let whole = DrawnPanel::whole(&(Props, vec![Props], Rect::new(1172., 42., 270., 800.)));
        let half = DrawnPanel {
            shown: Rect {
                x: 1307.,
                w: 135.,
                ..whole.shown
            },
            ..whole.clone()
        };
        let next = half.mixed(&whole, 0.5);
        assert_eq!((next.shown.w, next.size), (202.5, (270., 800.)));
        assert_eq!(half.mixed(&whole, 1.), whole);
        // A whole one that is given another size is laid out anew on the way.
        let low = DrawnPanel::whole(&(Props, vec![Props], Rect::new(1172., 42., 270., 400.)));
        assert_eq!(whole.mixed(&low, 0.5).size, (270., 600.));
    }
}
