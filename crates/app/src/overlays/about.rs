//! What this program is.

use gpui::{Context, Div, Styled, div, prelude::*, px};

use crate::{NAME, widgets::link, workspace::Workspace};

impl Workspace {
    pub(super) fn about_view(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let line = |s: String| div().mt(px(8.)).text_color(theme.ink2).child(s);
        div()
            .w(px(440.))
            .px(px(26.))
            .pt(px(22.))
            .pb(px(24.))
            .rounded(px(14.))
            .bg(theme.float)
            .shadow(theme.lift())
            .child(self.window_heading(NAME, cx))
            .child(line(format!("Version {}, an early build.", env!("CARGO_PKG_VERSION"))))
            .child(line(
                "It opens, checks, simulates, edits and exports KiCad projects. Routing tracks and drawing schematics \
                 are still to come."
                    .into(),
            ))
            .child(line(
                "Free software under the GNU General Public Licence, version 3 or later.".into(),
            ))
            .child(line(
                "Set in Geist and IBM Plex Sans Condensed, both under the SIL Open Font Licence.".into(),
            ))
            .child(
                div().mt(px(12.)).flex().child(
                    link("toKeys", "Shortcuts", theme)
                        .on_click(cx.listener(|this, _, window, cx| this.run("keys", window, cx))),
                ),
            )
    }
}
