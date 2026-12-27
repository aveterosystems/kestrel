//! What is chosen for the open project alone, and the way to the setup of its board.

use gpui::{Context, prelude::*};

use super::{Group, Row};
use crate::{board_setup, widgets::button, workspace::Workspace};

impl Workspace {
    pub(super) fn project_settings(&self, cx: &mut Context<Self>) -> Vec<Group> {
        let mut groups = self.assistant_project_settings(cx);
        if self.is_available("setup") {
            let rows = board_setup::PAGES.map(|(page, name)| {
                let open = button(name, "Open", &self.theme)
                    .aria_label(format!("Open {name}"))
                    .debug_selector(|| format!("open {name}"))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_setup(Some(page), window, cx)));
                Row::new(name, open).found_by("board setup design rules")
            });
            groups.push(Group::new("Board setup", rows.into()));
        }
        if groups.is_empty() {
            let open = button("openProject", "Open", &self.theme)
                .debug_selector(|| "open a project".into())
                .on_click(cx.listener(|this, _, window, cx| this.run("open", window, cx)));
            groups.push(Group::new("This project", vec![Row::new("No project open", open)]));
        }
        groups
    }
}
