//! Putting all the parts of the window together.

use std::time::Instant;

use gpui::{
    AnyElement, App, Context, ExternalPaths, FocusHandle, Focusable, IntoElement, ParentElement, Render, Styled,
    Window, canvas, div, prelude::*, px,
};
use gpui_base::input::{Redo, Undo};

use crate::{
    commands::{OpenRecent, Run},
    fonts::lettered,
    layout::Side,
    widgets::press_watcher,
    workspace::{View, Workspace, motion::DrawnPlaces},
};

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let began = Instant::now();
        self.update_system_menus(cx);
        self.keep_comparison(window, cx);
        let changed = self.has_changes();
        // A Mac shows it by a dot in the close button.
        let mark = if changed && cfg!(not(target_os = "macos")) {
            "*"
        } else {
            ""
        };
        let title = match self.has_nothing_open() {
            true => crate::NAME.to_owned(),
            false => format!("{mark}{} – {}", self.design.name, crate::NAME),
        };
        if (title.as_str(), changed) != (self.title.0.as_str(), self.title.1) {
            window.set_window_title(&title);
            window.set_window_edited(changed);
            self.title = (title, changed);
        }

        let size = window.viewport_size();
        let size = (f32::from(size.width), f32::from(size.height));
        let layout = &self.settings.layout;
        let is_start = self.shows_start();
        self.frame = if is_start {
            // The panels would have nothing in them.
            layout.without_sides().arrange(size, self.panes())
        } else {
            layout.arrange(size, self.panes())
        };
        let twin = self.settings.layout.twin && self.view != View::Schematic;
        if !self.has_nothing_open() {
            let first = if twin {
                self.design.has_board
            } else {
                !self.design.sheets.is_empty()
            };
            self.frame.make_feet([first, self.design.has_board]);
        }
        let step = self.sliding.step(&self.frame, self.settings.layout.gap(), window, cx);
        self.keep_drawings_still(&step, cx);
        self.strip_places.borrow_mut().clear();
        let sides = [Side::Left, Side::Right].into_iter().zip(step.now.strips);
        let strips: Vec<_> = sides
            .filter(|(_, area)| area.w > 0.)
            .map(|(side, area)| self.panel_strip(side, area, cx))
            .collect();
        let mut panels = vec![];
        for (list, leaving) in [(&step.leaving, true), (&step.now.panels, false)] {
            for drawn in list {
                panels.push(self.panel_view(drawn, step.opacity(drawn.panel, leaving), window, cx));
            }
        }
        let gaps = if is_start { vec![] } else { self.frame.gaps.clone() };
        let gaps: Vec<_> = gaps
            .into_iter()
            .map(|(g, r)| self.gap_handle(g, step.gap(g, r), cx))
            .collect();

        let theme = self.theme.clone();
        let hint = theme.act.opacity(0.26);
        let bar = (!is_start).then(|| self.toolbar(step.now.bar, cx).into_any_element());
        let status = (!is_start).then(|| self.status_bar(window, cx).into_any_element());
        let middle = match is_start {
            true => vec![self.start_view(window, cx)],
            false => self.middle_view(&step.now, !twin, window, cx),
        };
        let probe = self.probe.clone();
        div()
            .id("window")
            .key_context("Workspace")
            .track_focus(&self.focus)
            .capture_action(cx.listener(|this, _: &Undo, window, cx| this.step_after_enter("undo", window, cx)))
            .capture_action(cx.listener(|this, _: &Redo, window, cx| this.step_after_enter("redo", window, cx)))
            .on_action(cx.listener(|this, a: &Run, window, cx| this.run_or_edit_text(a.id, window, cx)))
            .on_action(cx.listener(|this, a: &OpenRecent, window, cx| this.open_file(a.path.clone(), window, cx)))
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(theme.base)
            .text_color(theme.ink)
            .map(lettered)
            .text_size(px(12.5))
            .line_height(px(17.5))
            .child(press_watcher())
            .children(middle)
            // Over the edge of the middle panel, which the open view runs into.
            .child(self.title_bar(window, cx))
            .children(self.name_box_view(window, cx))
            .children(bar)
            .children(panels)
            .children(strips)
            .children(gaps)
            .children(status)
            .children(self.carried_view(window, cx))
            .children(self.hint_bar(window, cx))
            .children(self.overlay_view(window, cx))
            .children(self.foot_view(window, cx))
            .children(self.drag_layer(cx))
            .child(
                div()
                    .id("drop")
                    .absolute()
                    .size_full()
                    .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(hint))
                    .on_drop(cx.listener(|this, files: &ExternalPaths, window, cx| {
                        if let Some(p) = files.paths().first() {
                            this.open_file(p.clone(), window, cx);
                        }
                    })),
            )
            .when_some(probe, |s, probe| {
                s.child(canvas(|_, _, _| {}, move |_, _, _, _| probe(began)))
            })
    }
}

impl Workspace {
    /// The panel in the middle with the drawings in it.
    fn middle_view(
        &mut self,
        places: &DrawnPlaces,
        shows_sheets: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out = vec![self.middle_back().into_any_element()];
        out.extend(self.panes_view(places.panes, window, cx));
        out.extend(
            self.strips(places.feet, shows_sheets, window, cx)
                .into_iter()
                .map(IntoElement::into_any_element),
        );
        out.push(self.middle_edge().into_any_element());
        out
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
