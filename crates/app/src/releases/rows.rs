//! What is said of the newest release: in the About window, and at the foot of the window once something can be done.

use gpui::{Context, Div, Hsla, ParentElement, Styled, div, prelude::*, px};

use super::{REPOSITORY, Release, am_nightly};
use crate::{
    NAME, VERSION,
    widgets::{link, main_button, tick},
    workspace::Workspace,
};

impl Workspace {
    pub(crate) fn version_words(&self) -> String {
        match am_nightly() {
            true => format!("Version {VERSION}"),
            false => format!("Version {VERSION}, an early build."),
        }
    }

    /// An update that waits or couldn't be installed. The rest is only worth saying to who asks.
    pub(crate) fn release_status(&self) -> Option<(Hsla, &'static str)> {
        match &self.release {
            Release::Ready(..) => Some((self.theme.act, "Update ready")),
            Release::Failed(..) => Some((self.theme.warn, "Couldn't update")),
            _ => None,
        }
    }

    /// What is known, what can be done about it, and whether to ask at the start.
    pub(crate) fn release_rows(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let on = self.settings.look_for_releases;
        let words = match am_nightly() {
            true => "Update automatically",
            false => "Check for updates at startup",
        };
        div()
            .children(self.change_rows())
            .mt(px(8.))
            .child(self.release_row(cx))
            .children(self.nightly_rows(cx))
            .child(
                tick("look-at-start", words, on, theme).on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.look_for_releases = !on;
                    this.save_settings_soon(cx);
                    cx.notify();
                })),
            )
    }

    fn release_row(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let row = || {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .min_h(px(27.))
        };
        let again = |name: &'static str| {
            link("look", name, theme).on_click(cx.listener(|this, _, _, cx| {
                this.look_for_release(cx);
                cx.notify();
            }))
        };
        match &self.release {
            Release::NotAsked => row().child(again("Check for updates")),
            Release::Asking => row().child("Checking for updates…"),
            Release::Newest => row().child("You have the newest version.").child(again("Check again")),
            Release::Unknown => row()
                .child("Couldn't check for updates. Are you online?")
                .child(again("Try again")),
            Release::Newer(version) => {
                let page = format!("{REPOSITORY}/releases/tag/v{version}");
                row()
                    .child(format!("{NAME} {version} is out."))
                    .child(main_button("download", "Download", theme).on_click(move |_, _, cx| cx.open_url(&page)))
            }
            Release::Downloading(version) => row().child(format!("Downloading {version}…")),
            Release::Ready(version, _) => row().child(format!("{version} is ready.")).child(
                main_button("restart", "Restart to update", theme)
                    .on_click(cx.listener(|this, _, window, cx| this.restart_to_update(window, cx))),
            ),
            Release::Failed(version, why) => row()
                .child(div().min_w_0().child(format!("Couldn't install {version}. {why}")))
                .child(again("Try again").flex_none()),
        }
    }
}
