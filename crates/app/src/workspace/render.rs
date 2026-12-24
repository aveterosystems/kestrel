//! Putting all the parts of the window together.

use std::{sync::Arc, time::Instant};

use gpui::{
    App, Context, ExternalPaths, FocusHandle, Focusable, FontFeatures, IntoElement, ParentElement, Render, Styled,
    Window, canvas, div, prelude::*, px,
};
use gpui_base::motion::Easing;

use crate::{
    commands::{OpenRecent, Run},
    widgets::{Pressed, progress},
    workspace::{
        Workspace,
        motion::{DrawnPlaces, Moving},
    },
};

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let began = Instant::now();
        self.update_system_menus(cx);
        let title = format!("{} – {}", self.design.name, crate::NAME);
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }

        let size = window.viewport_size();
        let size = (f32::from(size.width), f32::from(size.height));
        self.frame = self.set.layout.arrange(size, self.panes(), &self.natural);
        if let Some((time, ease)) = self.next_move.take()
            && !cx.reduce_motion()
            && self.shown.bar.w > 0.
        {
            self.moving = Some(Moving {
                from: self.shown.clone(),
                at: Instant::now(),
                time,
                ease,
            });
        }

        // Where each thing is on its way from the old place to the new one.
        let mut now = DrawnPlaces {
            panels: self.frame.panels.clone(),
            bar: self.frame.bar,
            panes: self.frame.panes,
        };
        let mut leaving = vec![];
        let mut fade = 1.;
        let mut fresh = vec![];
        if let Some(m) = &self.moving {
            let p = progress(m.at, m.time, window, cx);
            if p >= 1. {
                self.moving = None;
            } else {
                let k = m.ease.sample(p);
                fade = Easing::EaseOut.sample((p * m.time as f32 / 200.).min(1.));
                for (panel, _, r) in &mut now.panels {
                    match m.from.panels.iter().find(|f| f.0 == *panel) {
                        Some(f) => *r = f.2.mix(r, k),
                        None => fresh.push(*panel),
                    }
                }
                if fade < 1. {
                    leaving.extend(
                        m.from
                            .panels
                            .iter()
                            .filter(|f| self.frame.panel(f.0).is_none())
                            .cloned(),
                    );
                }
                now.bar = m.from.bar.mix(&now.bar, k);
                for (r, f) in now.panes.iter_mut().zip(&m.from.panes) {
                    *r = f.mix(r, k);
                }
            }
        }
        self.shown = now.clone();

        let mut panels = vec![];
        for (list, out) in [(&leaving, true), (&now.panels, false)] {
            for (p, tabs, r) in list {
                let o = if out {
                    1. - fade
                } else if fresh.contains(p) {
                    fade
                } else {
                    1.
                };
                panels.push(self.panel_view(*p, tabs, *r, o, window, cx));
            }
        }
        let gaps: Vec<_> = self
            .frame
            .gaps
            .clone()
            .into_iter()
            .map(|(g, r)| self.gap_handle(g, r, cx))
            .collect();

        let t = self.t.clone();
        let hint = t.act.opacity(0.26);
        let bar = self.toolbar(now.bar, window, cx);
        let probe = self.probe.clone();
        div()
            .id("window")
            .key_context("Workspace")
            .track_focus(&self.focus)
            .capture_any_mouse_down(|e, _, cx| cx.set_global(Pressed(e.position)))
            .on_action(cx.listener(|this, a: &Run, window, cx| this.run(a.id, window, cx)))
            .on_action(cx.listener(|this, a: &OpenRecent, _, cx| this.open_file(a.path.clone(), cx)))
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(t.base)
            .text_color(t.ink)
            .font_family("Geist")
            .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
            .text_size(px(12.5))
            .line_height(px(17.5))
            .child(self.title_bar(window, cx))
            .children(self.panes_view(now.panes, cx))
            .child(bar)
            .children(panels)
            .children(gaps)
            .child(self.status_bar(window, cx))
            .children(self.carried_view(window, cx))
            .children(self.hint_bar(window, cx))
            .children(self.overlay_view(window, cx))
            .children(self.toast_view(window, cx))
            .children(self.drag_layer(cx))
            .child(
                div()
                    .id("drop")
                    .absolute()
                    .size_full()
                    .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(hint))
                    .on_drop(cx.listener(|this, files: &ExternalPaths, _, cx| {
                        if let Some(p) = files.paths().first() {
                            this.open_file(p.clone(), cx);
                        }
                    })),
            )
            .when_some(probe, |s, probe| {
                s.child(canvas(|_, _, _| {}, move |_, _, _, _| probe(began)))
            })
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
