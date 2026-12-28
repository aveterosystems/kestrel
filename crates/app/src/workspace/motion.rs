//! Sliding everything to its place in a new layout, while the drawings stay where they are, or all in view.

use std::time::Instant;

use gpui::{Context, Window};
use gpui_base::motion::Easing;

use crate::{
    drawings::DrawingId,
    layout::{Frame, Gap, Panel, Rect},
    widgets::progress,
    workspace::{
        Workspace,
        drawers::{DrawnPanel, between, shut_place, side_of},
    },
};

/// Everything on its way from where it was to where the layout wants it.
#[derive(Default)]
pub(crate) struct Sliding {
    pub drawn: DrawnPlaces,
    pub moving: Option<Moving>,
    /// How long the next change of layout takes, in milliseconds, and how it speeds up and slows down.
    pub next: Option<(u64, Easing)>,
    /// How often each panel was let go somewhere. Its button is then there at once, as the pointer has carried it.
    pub drops: [usize; Panel::ALL.len()],
}

/// Everything that slides when the layout changes, where it was last drawn.
#[derive(Clone, Default)]
pub(crate) struct DrawnPlaces {
    pub panels: Vec<DrawnPanel>,
    /// The buttons at the left and right edges.
    pub strips: [Rect; 2],
    pub bar: Rect,
    pub panes: [Rect; 2],
    pub feet: [Rect; 2],
    pub(super) window: (f32, f32),
}

impl DrawnPlaces {
    /// Whether only panels came, went or changed size on the way to other places: the same drawings are on show in
    /// the same window, and share another area than before.
    fn differs_by_panels(&self, to: &Self) -> bool {
        let shown = |places: &Self| places.panes.map(|pane| pane.w > 1.);
        let area = |places: &Self| {
            let shown = places.panes.iter().filter(|pane| pane.w > 1.);
            shown.fold([f32::MAX, f32::MAX, 0., 0.], |[x, y, right, bottom], pane| {
                [
                    x.min(pane.x),
                    y.min(pane.y),
                    right.max(pane.right()),
                    bottom.max(pane.bottom()),
                ]
            })
        };
        self.window == to.window && shown(self) == shown(to) && area(self) != area(to)
    }
}

/// A slide to a new layout.
pub(crate) struct Moving {
    pub(super) from: DrawnPlaces,
    pub(super) at: Instant,
    pub(super) time: u64,
    pub(super) ease: Easing,
}

/// Where everything is drawn in this frame.
pub(crate) struct Step {
    pub(super) now: DrawnPlaces,
    /// Panels that were in the old layout only.
    pub(super) leaving: Vec<DrawnPanel>,
    /// Those that take the place of another. They fade in over it by `fade`, and all others are solid.
    replacing: Vec<Panel>,
    fade: f32,
    /// How far the middle of each drawing area has gone since the last frame, if what it shows is to stay put.
    went: [[f64; 2]; 2],
}

impl Sliding {
    /// Starts a move if one was asked for, and says how far everything has come.
    pub(crate) fn step(&mut self, frame: &Frame, gap: f32, window: &mut Window, cx: &mut Context<Workspace>) -> Step {
        if let Some((time, ease)) = self.next.take()
            && !cx.reduce_motion()
            && self.drawn.bar.w > 0.
        {
            self.moving = Some(Moving {
                from: self.drawn.clone(),
                at: Instant::now(),
                time,
                ease,
            });
        }
        let mut step = Step {
            now: DrawnPlaces {
                panels: frame.panels.iter().map(DrawnPanel::whole).collect(),
                strips: frame.strips,
                bar: frame.bar,
                panes: frame.panes,
                feet: frame.feet,
                window: frame.window,
            },
            leaving: vec![],
            replacing: vec![],
            fade: 1.,
            went: [[0.; 2]; 2],
        };
        let from = self.moving.as_ref().map_or(&self.drawn, |moving| &moving.from);
        let is_still = from.differs_by_panels(&step.now);
        if let Some(m) = &self.moving {
            let p = progress(m.at, m.time, window, cx);
            if p >= 1. {
                self.moving = None;
            } else {
                step.blend(m, p, gap);
            }
        }
        if is_still {
            let middle = |pane: Rect| [pane.x + pane.w / 2., pane.y + pane.h / 2.].map(f64::from);
            for (i, went) in step
                .went
                .iter_mut()
                .enumerate()
                .filter(|(i, _)| step.now.panes[*i].w > 1.)
            {
                let (was, now) = (middle(self.drawn.panes[i]), middle(step.now.panes[i]));
                *went = [now[0] - was[0], now[1] - was[1]];
            }
        }
        self.drawn = step.now.clone();
        step
    }
}

impl Workspace {
    /// Keeps the drawings where they are in the window when a panel beside them comes, goes or changes size. One that
    /// is all in view is fitted to its new room instead.
    pub(super) fn keep_drawings_still(&self, step: &Step, cx: &mut Context<Self>) {
        for drawing in [DrawingId::Sheet, DrawingId::Board] {
            let went = step.went[self.pane_of(drawing)];
            if went != [0.; 2] {
                self.move_view(drawing, cx, |eye| eye.stay(went));
            }
        }
    }
}

impl Step {
    /// Puts everything part of the way between its old place and its new one.
    fn blend(&mut self, moving: &Moving, p: f32, gap: f32) {
        let k = moving.ease.sample(p);
        self.fade = Easing::EaseOut.sample((p * moving.time as f32 / 200.).min(1.));
        self.move_panels(&moving.from, k, gap);
        for (i, strip) in self.now.strips.iter_mut().enumerate().filter(|(_, strip)| strip.w > 0.) {
            // One that is new comes in from the edge of the window.
            let away = if i == 0 { -strip.w - gap } else { strip.w + gap };
            let hidden = Rect::new(strip.x + away, strip.y, strip.w, strip.h);
            let from = Some(moving.from.strips[i]).filter(|from| from.w > 0.).unwrap_or(hidden);
            *strip = from.mix(strip, k);
        }
        self.now.bar = moving.from.bar.mix(&self.now.bar, k);
        for (r, f) in self.now.panes.iter_mut().zip(&moving.from.panes) {
            *r = f.mix(r, k);
        }
        for (r, f) in self.now.feet.iter_mut().zip(&moving.from.feet) {
            *r = f.mix(r, k);
        }
    }

    fn move_panels(&mut self, from: &DrawnPlaces, k: f32, gap: f32) {
        let to = self.now.clone();
        for panel in &mut self.now.panels {
            // One that goes to another side comes out there, and does not fly over the drawings.
            let side = side_of(&panel.shown, &to.bar);
            let same = |old: &&DrawnPanel| old.panel == panel.panel && side_of(&old.shown, &from.bar) == side;
            if let Some(old) = from.panels.iter().find(same) {
                *panel = old.mixed(panel, k);
                continue;
            }
            let shut = shut_place(panel, &to, from, gap);
            if shut.w > 0. && shut.h > 0. {
                self.replacing.push(panel.panel);
            }
            panel.shown = between(&shut, &panel.shown, k);
        }
        let is_gone = |old: &&DrawnPanel| to.panels.iter().all(|new| new.panel != old.panel);
        for old in from.panels.iter().filter(is_gone) {
            let shut = shut_place(old, from, &to, gap);
            self.leaving.push(DrawnPanel {
                shown: between(&old.shown, &shut, k),
                ..old.clone()
            });
        }
    }

    /// Where a gap is drawn. The line between the two drawings goes with them, and the others can't be seen.
    pub(crate) fn gap(&self, gap: Gap, place: Rect) -> Rect {
        if gap != Gap::Split {
            return place;
        }
        let [one, two] = self.now.panes;
        if place.w > place.h {
            Rect::new(one.x, one.y.max(two.y) - place.h, one.w, place.h)
        } else {
            Rect::new(one.x.max(two.x) - place.w, one.y, place.w, one.h)
        }
    }

    /// How solid a panel is drawn.
    pub(crate) fn opacity(&self, panel: Panel, leaving: bool) -> f32 {
        if self.replacing.contains(&panel) && !leaving {
            self.fade
        } else {
            1.
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ecad_model::Point;
    use gpui::{Entity, TestAppContext, VisualTestContext, px, size};

    use super::*;
    use crate::{
        layout::{Panes, Side, TableTab, built_in},
        workspace::tests::open,
    };

    /// Draws each frame until everything is in its place, as a test asks for none by itself.
    fn end_slide(
        view: &Entity<Workspace>,
        cx: &mut VisualTestContext,
        mut on_the_way: impl FnMut(&mut VisualTestContext),
    ) {
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        while view.read_with(cx, |this, _| this.sliding.moving.is_some()) {
            on_the_way(cx);
            std::thread::sleep(Duration::from_millis(5));
            view.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
    }

    #[gpui::test]
    fn a_panel_that_opens_leaves_the_board_where_it_is(cx: &mut TestAppContext) {
        let (view, cx) = open(crate::example::design(), cx);
        cx.simulate_resize(size(px(1480.), px(872.)));
        view.update_in(cx, |this, window, cx| {
            this.run("vboard", window, cx);
            this.settings.layout = built_in("Two sides");
        });
        end_slide(&view, cx, |_| {});
        // The test draws no pictures, so the canvas is told its size here. Moved, the board is no longer all in view.
        let in_window = |cx: &mut VisualTestContext| {
            view.update(cx, |this, cx| {
                let pane = this.sliding.drawn.panes[1];
                let mut at = [0.; 2];
                this.move_view(DrawingId::Board, cx, |eye| {
                    eye.next([pane.w as u32, pane.h as u32], 1.);
                    at = eye.on_canvas(Point::mm(20., 20.));
                });
                [at[0] + f64::from(pane.x), at[1] + f64::from(pane.y)]
            })
        };
        in_window(cx);
        view.update(cx, |this, cx| {
            this.move_view(DrawingId::Board, cx, |eye| eye.pan([10., 0.]))
        });
        let before = in_window(cx);
        let assert_still = |now: [f64; 2], side: Side| {
            let went = (now[0] - before[0]).hypot(now[1] - before[1]);
            assert!(went < 1., "{side:?}: {before:?} {now:?}");
        };
        for side in [Side::Bottom, Side::Left, Side::Right, Side::Bottom] {
            let pane = view.read_with(cx, |this, _| this.sliding.drawn.panes[1]);
            view.update_in(cx, |this, window, cx| this.toggle_side(side, window, cx));
            end_slide(&view, cx, |cx| assert_still(in_window(cx), side));
            assert_ne!(view.read_with(cx, |this, _| this.sliding.drawn.panes[1]), pane);
            assert_still(in_window(cx), side);
        }
    }

    #[gpui::test]
    fn a_board_all_in_view_stays_so_when_a_panel_opens(cx: &mut TestAppContext) {
        let (view, cx) = open(crate::example::design(), cx);
        cx.simulate_resize(size(px(1480.), px(872.)));
        view.update_in(cx, |this, window, cx| this.run("vboard", window, cx));
        end_slide(&view, cx, |_| {});
        let is_fitted = |cx: &mut VisualTestContext| {
            view.update(cx, |this, cx| {
                let pane = this.sliding.drawn.panes[1];
                let mut zooms = [None; 2];
                this.move_view(DrawingId::Board, cx, |eye| {
                    eye.next([pane.w as u32, pane.h as u32], 1.);
                    zooms[0] = eye.zoom();
                    eye.still = true;
                    eye.fit();
                    zooms[1] = eye.zoom();
                });
                (zooms[0] == zooms[1], zooms[1])
            })
        };
        let (_, before) = is_fitted(cx);
        view.update_in(cx, |this, window, cx| this.show_table(TableTab::Nets, window, cx));
        end_slide(&view, cx, |_| {});
        let (is_all, now) = is_fitted(cx);
        assert!(is_all && now < before, "{before:?} {now:?}");
    }

    #[test]
    fn the_line_between_two_drawings_goes_with_them() {
        for (stack, swap) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut layout = built_in("Two sides");
            (layout.stack, layout.swap) = (stack, swap);
            let places = |panes: Panes| {
                let frame = layout.arrange((1480., 872.), panes);
                (
                    frame.panes,
                    frame.gaps.iter().find(|(gap, _)| *gap == Gap::Split).copied(),
                )
            };
            let (alone, (both, line)) = (places(Panes::Second).0, places(Panes::Both));
            let line = line.expect("two drawings are parted by a line").1;
            let step = |k: f32| Step {
                now: DrawnPlaces {
                    panes: [0, 1].map(|i| alone[i].mix(&both[i], k)),
                    ..Default::default()
                },
                leaving: vec![],
                replacing: vec![],
                fade: 1.,
                went: [[0.; 2]; 2],
            };
            let there = step(1.).gap(Gap::Split, line);
            assert!(
                (there.x - line.x).abs() + (there.y - line.y).abs() < 0.01,
                "{there:?} {line:?}"
            );
            let (start, half) = (step(0.).gap(Gap::Split, line), step(0.5).gap(Gap::Split, line));
            let along = |r: Rect| if stack { r.y } else { r.x };
            let middle = (along(start) + along(there)) / 2.;
            assert!(
                along(start) != along(there) && (along(half) - middle).abs() < 0.01,
                "{start:?} {half:?}"
            );
        }
    }

    #[gpui::test]
    fn a_panel_taken_to_another_side_never_crosses_the_drawings(cx: &mut TestAppContext) {
        let (view, cx) = open(crate::example::design(), cx);
        cx.simulate_resize(size(px(1480.), px(872.)));
        view.update_in(cx, |this, window, cx| this.run("vboard", window, cx));
        end_slide(&view, cx, |_| {});
        view.update(cx, |this, cx| {
            this.change_layout(cx, |l| l.move_to(Panel::Props, Side::Left, 0))
        });
        let mut seen = 0;
        end_slide(&view, cx, |cx| {
            let drawn = view.read_with(cx, |this, _| this.sliding.drawn.clone());
            let props = drawn
                .panels
                .iter()
                .find(|p| p.panel == Panel::Props)
                .expect("it is open");
            assert!(props.shown.right() <= drawn.bar.x, "{props:?} {:?}", drawn.bar);
            seen += usize::from(!props.is_whole());
        });
        assert!(seen > 0, "it comes out bit by bit");
    }
}
