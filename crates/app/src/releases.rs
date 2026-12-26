//! Whether a newer release of the program is out. It asks GitHub for the list of releases, sends nothing of the user
//! or the design, and installs nothing: the user downloads it from the page of the release.

use std::process::{Command, Stdio};

use gpui::{Context, Div, ParentElement, Styled, Window, div, prelude::*, px};
use semver::Version;
use serde::Deserialize;

use crate::{
    NAME,
    background::in_background,
    overlays::{Overlay, OverlayContent},
    widgets::{link, main_button, ms, tick},
    workspace::Workspace,
};

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// What is known of the newest release.
#[derive(Debug, Default, PartialEq)]
pub(crate) enum Release {
    #[default]
    NotAsked,
    Asking,
    /// The one that runs.
    Newest,
    Newer(Version),
    /// GitHub couldn't be reached, or gave no answer that can be read.
    Unknown,
}

/// A release as GitHub lists it.
#[derive(Deserialize)]
struct Listed {
    tag_name: String,
}

impl Workspace {
    /// Asks in the background, and says so if there is a newer one. Being offline is not worth a message.
    pub(crate) fn look_for_release(&mut self, cx: &mut Context<Self>) {
        if self.release == Release::Asking {
            return;
        }
        self.release = Release::Asking;
        let asked = in_background(ask, cx);
        cx.spawn(async move |this, cx| {
            let found = asked.await;
            // Fails only once the window has gone.
            let _ = this.update(cx, |this, cx| {
                this.release = match found {
                    Some(Ok(Some(version))) => Release::Newer(version),
                    Some(Ok(None)) => Release::Newest,
                    Some(Err(e)) => {
                        eprintln!("Couldn't look for a newer release: {e}");
                        Release::Unknown
                    }
                    None => Release::Unknown,
                };
                this.tell_of_release(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Says that there is a newer one, unless the answer is in sight. Another message is read first, such as that of
    /// a crash, or of the file that is being opened.
    fn tell_of_release(&self, cx: &mut Context<Self>) {
        let Release::Newer(version) = &self.release else { return };
        let words = format!("{NAME} {version} is out. Get it from Help > Check for updates.");
        cx.spawn(async move |this, cx| {
            while this.read_with(cx, |this, _| this.toast.is_some()).unwrap_or(false) {
                cx.background_executor().timer(ms(500)).await;
            }
            // Fails only once the window has gone.
            let _ = this.update(cx, |this, cx| {
                let about = |o: &Overlay| matches!(o.what, OverlayContent::About);
                if !this.overlay.as_ref().is_some_and(about) {
                    this.flash(words, cx);
                }
            });
        })
        .detach();
    }

    /// The command for it, which shows the answer in the About window.
    pub(crate) fn show_release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.release, Release::Newer(_)) {
            self.look_for_release(cx);
        }
        self.run("about", window, cx);
    }

    /// What is known, what can be done about it, and whether to ask at the start.
    pub(crate) fn release_rows(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let on = self.settings.look_for_releases;
        let row = || div().flex().items_center().justify_between().gap(px(10.)).h(px(27.));
        let again = |name: &'static str| {
            link("look", name, theme).on_click(cx.listener(|this, _, _, cx| {
                this.look_for_release(cx);
                cx.notify();
            }))
        };
        let known = match &self.release {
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
        };
        div().mt(px(12.)).child(known).child(
            tick("look-at-start", "Check for updates at startup", on, theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.settings.look_for_releases = !on;
                    this.save_settings_soon(cx);
                    cx.notify();
                },
            )),
        )
    }
}

/// The newest release if it is newer than this one. `curl` comes with macOS and Windows, and with most of Linux.
fn ask() -> Result<Option<Version>, String> {
    let mine = Version::parse(env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string())?;
    let list = REPOSITORY.replacen("github.com", "api.github.com/repos", 1) + "/releases";
    let mut curl = Command::new("curl");
    curl.args([
        "--silent",
        "--show-error",
        "--fail",
        "--proto",
        "=https",
        "--max-time",
        "15",
    ]);
    curl.arg(list).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        curl.creation_flags(CREATE_NO_WINDOW);
    }
    let out = curl.output().map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    newer(&out.stdout, &mine).map_err(|e| e.to_string())
}

/// The newest release in GitHub's answer, if it is newer than `mine`. An alpha is only for those who run one.
fn newer(answer: &[u8], mine: &Version) -> serde_json::Result<Option<Version>> {
    let all: Vec<Listed> = serde_json::from_slice(answer)?;
    let versions = all
        .iter()
        .filter_map(|r| Version::parse(r.tag_name.strip_prefix('v')?).ok());
    Ok(versions
        .filter(|v| v > mine && (v.pre.is_empty() || !mine.pre.is_empty()))
        .max())
}

#[cfg(test)]
mod tests {
    use gpui::{Entity, TestAppContext, VisualTestContext};

    use super::*;
    use crate::{design::Design, workspace::tests::open};

    fn found(tags: &[&str], mine: &str) -> Option<String> {
        let list: Vec<_> = tags
            .iter()
            .map(|t| serde_json::json!({ "tag_name": t, "draft": false }))
            .collect();
        let answer = serde_json::to_vec(&list).unwrap();
        newer(&answer, &Version::parse(mine).unwrap())
            .unwrap()
            .map(|v| v.to_string())
    }

    #[test]
    fn only_a_newer_release_is_found() {
        assert_eq!(found(&[], "0.1.0-alpha.1"), None);
        assert_eq!(found(&["v0.1.0-alpha.1"], "0.1.0-alpha.1"), None);
        assert_eq!(found(&["v0.1.0-alpha.1"], "0.1.0-alpha.2"), None);
        // By number and not by letter, whatever order they are listed in.
        let tags = ["v0.1.0-alpha.2", "v0.1.0-alpha.10", "v0.1.0-alpha.9"];
        assert_eq!(found(&tags, "0.1.0-alpha.1").as_deref(), Some("0.1.0-alpha.10"));
        assert_eq!(found(&["v0.1.0"], "0.1.0-alpha.10").as_deref(), Some("0.1.0"));
    }

    #[test]
    fn an_alpha_is_only_for_those_who_run_one() {
        assert_eq!(found(&["v0.2.0-alpha.1"], "0.1.0"), None);
        assert_eq!(found(&["v0.2.0-alpha.1", "v0.1.1"], "0.1.0").as_deref(), Some("0.1.1"));
    }

    #[test]
    fn what_is_no_version_is_passed_over_and_what_is_no_list_is_an_error() {
        assert_eq!(
            found(&["keep-heat", "v../../evil", "v0.3.0"], "0.1.0").as_deref(),
            Some("0.3.0")
        );
        let limited = br#"{"message":"API rate limit exceeded"}"#;
        assert!(newer(limited, &Version::new(0, 1, 0)).is_err());
    }

    #[gpui::test]
    fn it_is_said_after_another_message_and_not_where_it_is_in_sight(cx: &mut TestAppContext) {
        let (view, cx) = open(Design::nothing(), cx);
        let said = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
            cx.executor().advance_clock(ms(600));
            cx.run_until_parked();
            view.read_with(cx, |this, _| this.toast.as_ref().map(|t| t.text.to_string()))
        };
        view.update(cx, |this, cx| {
            this.release = Release::Newer(Version::new(9, 0, 0));
            this.flash("Opening a board.", cx);
            this.tell_of_release(cx);
        });
        assert_eq!(said(&view, cx).as_deref(), Some("Opening a board."));
        view.update(cx, |this, _| this.toast = None);
        assert!(said(&view, cx).unwrap().contains("9.0.0 is out"));
        view.update_in(cx, |this, window, cx| {
            this.toast = None;
            this.show_release(window, cx);
            this.tell_of_release(cx);
            // Known already, so nothing was asked.
            assert_eq!(this.release, Release::Newer(Version::new(9, 0, 0)));
        });
        assert_eq!(said(&view, cx), None);
        for release in [Release::NotAsked, Release::Asking, Release::Newest, Release::Unknown] {
            view.update(cx, |this, cx| {
                this.release = release;
                this.tell_of_release(cx);
                cx.notify();
            });
            assert_eq!(said(&view, cx), None);
        }
    }
}
