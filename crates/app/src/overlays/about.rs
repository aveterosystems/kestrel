//! What this program is.

use gpui::{Context, Div, Styled, div, prelude::*, px};

use crate::{
    NAME,
    overlays::INSET,
    widgets::{icon, icons, link},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn about_view(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let line = |s: String| div().mt(px(8.)).text_color(theme.ink2).child(s);
        let body = div()
            .px(px(INSET))
            .child(div().text_color(theme.act).child(icon(icons::MARK).size(px(72.))))
            .child(line(format!("Version {}, an early build.", env!("CARGO_PKG_VERSION"))))
            .child(line(
                "A PCB editor for KiCad projects with built-in simulation. No board has been manufactured from \
                    its files yet, so run KiCad's checks before ordering."
                    .into(),
            ))
            .child(line(
                "Free software under the GNU General Public Licence, version 3 or later.".into(),
            ))
            .child(line(
                "Fonts: Geist and IBM Plex Sans Condensed, SIL Open Font Licence.".into(),
            ))
            .child(
                div().mt(px(12.)).flex().child(
                    link("toKeys", "Shortcuts", theme)
                        .on_click(cx.listener(|this, _, window, cx| this.run("keys", window, cx))),
                ),
            );
        div().child(self.window_frame("about", NAME, 440., cx).child(body))
    }
}
