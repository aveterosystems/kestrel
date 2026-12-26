//! Which versions there are, and a line for one.

use std::sync::Arc;

use ecad_compare::versions::{Revision, home, revisions};
use gpui::{Context, Div, ParentElement, Stateful, Styled, div, prelude::*, px};

use crate::{
    theme::Theme,
    versions::Versions,
    widgets::{press, wash},
    workspace::Workspace,
};

impl Workspace {
    /// Reads the versions again. What there was stays until then.
    pub(crate) fn list_versions(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.file.clone() else {
            self.versions.list = Some(Arc::default());
            return;
        };
        let found = cx.background_spawn(async move { (home(&file), revisions(&file)) });
        self.versions.listing = Some(cx.spawn(async move |this, cx| {
            let (home, list) = found.await;
            let _ = this.update(cx, |this, cx| {
                let versions = &mut this.versions;
                (versions.home, versions.list) = (Some(home), Some(Arc::new(list)));
                versions.listing = None;
                cx.notify();
            });
        }));
    }

    /// Another design is open. What is known of versions goes by their commits, so it holds for the same project.
    pub(crate) fn forget_versions(&mut self, is_same_project: bool) {
        let looks = std::mem::take(&mut self.versions.looks);
        self.versions = Versions {
            looks: if is_same_project { looks } else { Default::default() },
            ..Default::default()
        };
    }
}

/// A version in a list: what its message says, and when and by whom.
pub(crate) fn version_line(at: usize, version: &Revision, on: bool, theme: &Theme) -> Stateful<Div> {
    let about = format!("{}, {}", version.date, version.author);
    press(("version", at), format!("{}, {about}", version.subject), theme)
        .aria_selected(on)
        .py(px(5.))
        .px(px(9.))
        .rounded(px(8.))
        .flex_col()
        .items_start()
        .whitespace_normal()
        .when(on, |s| s.bg(theme.pick).text_color(theme.pick_ink))
        .when(!on, |s| s.child(wash(theme.raised, 8.)))
        .child(
            div()
                .relative()
                .w_full()
                .line_height(px(18.))
                .text_ellipsis()
                .line_clamp(2)
                .child(version.subject.clone()),
        )
        .child(
            div()
                .relative()
                .w_full()
                .truncate()
                .text_size(px(12.))
                .line_height(px(17.))
                .text_color(if on { theme.pick_ink } else { theme.ink3 })
                .child(about),
        )
}
