//! Whether a newer release of the program is out. It asks GitHub for the list of releases, and sends nothing of the
//! user or the design. A release is downloaded by the user from its page. A nightly, which is built every few hours
//! from what was merged, downloads the next one itself and becomes it when it quits.
//!
//! - `asking`: getting the list and choosing from it.
//! - `installing`: downloading a package and putting what is in it in the place of this program.
//! - `nightlies`: which nightly this is, and going to another one.
//! - `rows`: what the About window and the foot of the window say of it.

mod asking;
mod installing;
mod nightlies;
mod rows;
#[cfg(test)]
mod tests;

use std::{path::Path, time::Duration};

use gpui::{App, Context, Window};
use semver::Version;

use crate::{
    NAME, VERSION,
    background::in_background,
    editing::Then,
    overlays::{Overlay, OverlayContent},
    widgets::ms,
    workspace::Workspace,
};
use asking::{Found, Package, ask};
use installing::Waiting;
pub(crate) use nightlies::Nightlies;

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
/// How often a nightly asks again.
const AGAIN: Duration = Duration::from_secs(60 * 60);
/// How the package for this system ends, from `scripts/package.sh`.
const PACKAGE: &str = if cfg!(target_os = "macos") {
    "macos-arm64.dmg"
} else if cfg!(windows) {
    "windows-x86_64.zip"
} else {
    "linux-x86_64.tar.gz"
};

/// What is known of the newest release.
#[derive(Debug, Default, PartialEq)]
pub(crate) enum Release {
    #[default]
    NotAsked,
    Asking,
    /// The one that runs.
    Newest,
    Newer(Version),
    /// A nightly on its way.
    Downloading(Version),
    /// A nightly that is used from the next start.
    Ready(Version, Waiting),
    /// A nightly that couldn't be installed, and why.
    Failed(Version, String),
    /// GitHub couldn't be reached, or gave no answer that can be read.
    Unknown,
}

fn is_nightly(version: &Version) -> bool {
    version.pre.starts_with("nightly.")
}

/// Whether this build is a nightly.
fn am_nightly() -> bool {
    Version::parse(VERSION).is_ok_and(|mine| is_nightly(&mine))
}

/// The file that this program comes in.
fn package_name() -> String {
    format!("{}-{PACKAGE}", NAME.replace(' ', "-"))
}

/// Installs a package in the place of this program.
pub(crate) fn update_from(package: &Path) {
    let done = Waiting::unpack(package).and_then(|waiting| waiting.take_its_place().map_err(|e| e.to_string()));
    match done {
        Ok(()) => println!("Updated."),
        Err(e) => {
            eprintln!("Couldn't update: {e}");
            std::process::exit(1);
        }
    }
}

impl Workspace {
    /// Asks at the start, and a nightly every hour after that, for as long as the user wants it.
    pub(crate) fn watch_releases(&mut self, cx: &mut Context<Self>) {
        installing::remember_the_place();
        cx.spawn(async move |this, cx| {
            loop {
                let ask = this.update(cx, |this, cx| {
                    if this.settings.look_for_releases {
                        this.look_for_release(cx);
                    }
                });
                if ask.is_err() || !am_nightly() {
                    return;
                }
                cx.background_executor().timer(AGAIN).await;
            }
        })
        .detach();
    }

    /// Asks in the background, and says so if there is a newer one. Being offline is not worth a message.
    pub(crate) fn look_for_release(&mut self, cx: &mut Context<Self>) {
        if self.is_release_busy() {
            return;
        }
        self.release = Release::Asking;
        let asked = in_background(ask, cx);
        cx.spawn(async move |this, cx| {
            let found = asked.await;
            // Fails only once the window has gone.
            let _ = this.update(cx, |this, cx| {
                this.release = match found {
                    Some(Ok(Some(Found { version, package, .. }))) => match package {
                        Some(package) => this.download_release(version, package, cx),
                        None => Release::Newer(version),
                    },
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

    /// Whether asking again would get in the way of what goes on already.
    fn is_release_busy(&self) -> bool {
        matches!(
            self.release,
            Release::Asking | Release::Downloading(_) | Release::Ready(..)
        )
    }

    /// Downloads a nightly, which then waits until this program quits.
    fn download_release(&self, version: Version, package: Package, cx: &mut Context<Self>) -> Release {
        let downloaded = in_background(move || Waiting::download(&package), cx);
        let downloading = Release::Downloading(version.clone());
        cx.spawn(async move |this, cx| {
            let done = downloaded
                .await
                .unwrap_or_else(|| Err("The download couldn't be unpacked.".into()));
            // Fails only once the window has gone.
            let _ = this.update(cx, |this, cx| {
                this.release = match done {
                    Ok(waiting) => {
                        install_on_quit(waiting.clone(), cx);
                        Release::Ready(version, waiting)
                    }
                    Err(why) => {
                        eprintln!("Couldn't install {version}: {why}");
                        Release::Failed(version, why)
                    }
                };
                this.tell_of_release(cx);
                cx.notify();
            });
        })
        .detach();
        downloading
    }

    /// Starts again as the newer build, with the same project open.
    pub(crate) fn restart(&mut self, cx: &mut Context<Self>) {
        if let Release::Ready(_, waiting) = &self.release {
            cx.set_restart_path(waiting.program().to_owned());
        }
        let open = self.settings.recent.first().filter(|_| !self.has_nothing_open());
        cx.set_restart_arguments(open.into_iter().map(|path| path.clone().into()).collect());
        cx.restart();
    }

    /// Says that there is a newer one, unless the answer is in sight. Another message is read first, such as that of
    /// a crash, or of the file that is being opened.
    fn tell_of_release(&self, cx: &mut Context<Self>) {
        let words = match &self.release {
            Release::Newer(version) => format!("{NAME} {version} is out. Get it from Help > Check for updates."),
            Release::Ready(..) => "An update is ready. Restart to install it.".into(),
            _ => return,
        };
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

    /// Asks about unsaved changes first.
    fn restart_to_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(Then::Restart, window, cx);
    }
}

/// The window has gone by the time the program quits, so this is up to the program.
fn install_on_quit(waiting: Waiting, cx: &mut App) {
    cx.on_app_quit(move |_| {
        if let Err(e) = waiting.take_its_place() {
            eprintln!("Couldn't install the update: {e}");
        }
        async {}
    })
    .detach();
}
