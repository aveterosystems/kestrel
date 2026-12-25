//! What stands in place of the drawings while no project is open: opening one, making one, and those opened lately.

use std::path::{Path, PathBuf};

use gpui::{AnyElement, Context, FontWeight, Stateful, Styled, div, prelude::*, px};

use crate::{
    NAME,
    settings::home::from_home,
    widgets::{button, heading, main_button, press, wash},
    workspace::Workspace,
};

/// As many as fit in the smallest window.
const LATELY: usize = 6;

impl Workspace {
    /// Whether the window has no project, not even an example.
    pub(crate) fn has_nothing_open(&self) -> bool {
        self.file.is_none() && !self.design.has_board && self.design.sheets.is_empty()
    }

    pub(super) fn start_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let run = |id| cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, window, cx| this.run(id, window, cx));
        let buttons = div()
            .mt(px(16.))
            .flex()
            .gap(px(8.))
            .child(main_button("openProject", "Open a project", theme).on_click(run("open")))
            .child(button("newProject", "New project", theme).on_click(run("new")));
        let lately: Vec<_> = self.settings.recent.iter().take(LATELY).cloned().collect();
        let lately: Vec<_> = lately
            .into_iter()
            .enumerate()
            .map(|(i, path)| self.lately_line(i, path, cx))
            .collect();
        let theme = &self.theme;
        let body = div()
            .w(px(400.))
            .max_w_full()
            .child(
                div()
                    .text_size(px(22.))
                    .line_height(px(28.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(NAME),
            )
            .child(
                div()
                    .mt(px(6.))
                    .text_color(theme.ink2)
                    .child("Open a KiCad project, board or schematic, or drop one here."),
            )
            .child(buttons)
            .when(!lately.is_empty(), |s| {
                s.child(div().mt(px(10.)).child(heading("Opened lately")))
                    .child(div().mx(px(-10.)).children(lately))
            });
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .px(px(24.))
            .child(body)
            .into_any_element()
    }

    fn lately_line(&self, i: usize, path: PathBuf, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let theme = &self.theme;
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let folder = from_home(path.parent().unwrap_or(Path::new("")));
        press(("lately", i), format!("Open {name} in {folder}"), theme)
            .debug_selector(|| format!("lately {i}"))
            .w_full()
            .h(px(30.))
            .px(px(10.))
            .gap(px(12.))
            .rounded(px(8.))
            .child(wash(theme.raised, 8.))
            .child(div().relative().flex_none().max_w(px(190.)).truncate().child(name))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme.ink3)
                    .child(folder),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.open_file(path.clone(), window, cx)))
    }
}
