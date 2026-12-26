//! Putting all the parts of the window together.

use std::{sync::Arc, time::Instant};

use gpui::{
    App, Context, ExternalPaths, FocusHandle, Focusable, FontFeatures, IntoElement, ParentElement, Render, Styled,
    Window, canvas, div, prelude::*, px,
};
use gpui_base::input::{Redo, Undo};

use crate::{
    commands::{OpenRecent, Run},
    widgets::Pressed,
    workspace::{View, Workspace},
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
        let title = format!("{mark}{} – {}", self.design.name, crate::NAME);
        if (title.as_str(), changed) != (self.title.0.as_str(), self.title.1) {
            window.set_window_title(&title);
            window.set_window_edited(changed);
            self.title = (title, changed);
        }

        let size = window.viewport_size();
        let size = (f32::from(size.width), f32::from(size.height));
        let layout = &self.settings.layout;
        self.frame = if self.has_nothing_open() && !self.in_library_editor() {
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
        let step = self.sliding.step(&self.frame, window, cx);
        self.keep_drawings_still(&step, cx);
        let mut panels = vec![];
        for (list, leaving) in [(&step.leaving, true), (&step.now.panels, false)] {
            for (p, tabs, r) in list {
                panels.push(self.panel_view(*p, tabs, *r, step.opacity(*p, leaving), window, cx));
            }
        }
        let gaps: Vec<_> = self
            .frame
            .gaps
            .clone()
            .into_iter()
            .map(|(g, r)| self.gap_handle(g, r, cx))
            .collect();

        let theme = self.theme.clone();
        let hint = theme.act.opacity(0.26);
        let bar = self.toolbar(step.now.bar, cx);
        let probe = self.probe.clone();
        div()
            .id("window")
            .key_context("Workspace")
            .track_focus(&self.focus)
            .capture_any_mouse_down(|e, _, cx| cx.set_global(Pressed(e.position)))
            .capture_action(cx.listener(|this, _: &Undo, window, cx| this.step_after_enter("undo", window, cx)))
            .capture_action(cx.listener(|this, _: &Redo, window, cx| this.step_after_enter("redo", window, cx)))
            .on_action(cx.listener(|this, a: &Run, window, cx| this.run_or_edit_text(a.id, window, cx)))
            .on_action(cx.listener(|this, a: &OpenRecent, window, cx| this.open_file(a.path.clone(), window, cx)))
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(theme.base)
            .text_color(theme.ink)
            .font_family("Geist")
            .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
            .text_size(px(12.5))
            .line_height(px(17.5))
            .child(self.middle_back())
            .children(self.panes_view(step.now.panes, cx))
            .children(self.strips(step.now.feet, !twin, window, cx))
            .child(self.middle_edge())
            // Over the edge of the middle panel, which the open view runs into.
            .child(self.title_bar(window, cx))
            .children(self.name_box_view(window, cx))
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

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
