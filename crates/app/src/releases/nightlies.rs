//! Which nightly this is, down to the change it was built from, and going to another one, such as back from one that
//! has something broken.

use gpui::{Context, Div, ParentElement, SharedString, Styled, div, prelude::*, px};
use jiff::civil::Date;
use semver::Version;

use super::{
    REPOSITORY, Release, am_nightly,
    asking::{Found, others},
};
use crate::{
    VERSION,
    background::in_background,
    widgets::{link, press, wash},
    workspace::Workspace,
};

/// The commit that this was built from and what it is called, from `scripts/package.sh`.
const CHANGE: Option<&str> = option_env!("ECAD_CHANGE");

/// The list of other nightlies, once the user asks for it.
#[derive(Default)]
pub(crate) enum Nightlies {
    #[default]
    Hidden,
    Asking,
    Listed(Vec<Found>),
    /// GitHub couldn't be reached, or gave no answer that can be read.
    Unknown,
}

/// The number and the day of `0.1.0-nightly.20261228.57`.
fn number_and_day(version: &Version) -> Option<(String, String)> {
    let mut parts = version.pre.split('.').skip(1);
    let day = Date::strptime("%Y%m%d", parts.next()?).ok()?;
    Some((parts.next()?.to_owned(), day.strftime("%-d %B").to_string()))
}

impl Workspace {
    /// The newest change in this nightly, and its commit.
    pub(super) fn change_rows(&self) -> Option<Div> {
        let (commit, change) = CHANGE.filter(|_| am_nightly())?.split_once(' ')?;
        let page = format!("{REPOSITORY}/commit/{commit}");
        let words = div()
            .text_color(self.theme.ink2)
            .child(format!("Newest change: {change}"));
        let see = link("commit", format!("Commit {commit}"), &self.theme).on_click(move |_, _, cx| cx.open_url(&page));
        Some(div().mt(px(4.)).child(words).child(div().flex().child(see)))
    }

    /// The other nightlies, or the way to them.
    pub(super) fn nightly_rows(&self, cx: &mut Context<Self>) -> Option<Div> {
        let grey = |words: &'static str| div().text_color(self.theme.ink3).child(words);
        let body = match &self.nightlies {
            Nightlies::Hidden | Nightlies::Unknown => {
                let show = link("nightlies", "Use another nightly", &self.theme);
                let show = show.on_click(cx.listener(|this, _, _, cx| this.show_nightlies(cx)));
                let failed = matches!(self.nightlies, Nightlies::Unknown);
                div()
                    .children(failed.then(|| grey("Couldn't get the list. Are you online?")))
                    .child(div().flex().child(show))
            }
            Nightlies::Asking => div().child(grey("Getting the list…")),
            Nightlies::Listed(all) if all.is_empty() => div().child(grey("There is no other nightly.")),
            Nightlies::Listed(all) => div()
                .child(grey("Going back switches automatic updates off."))
                .child(self.nightly_list(all, cx)),
        };
        am_nightly().then(|| body.mt(px(8.)))
    }

    fn nightly_list(&self, all: &[Found], cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let rows = all.iter().enumerate().filter_map(|(i, found)| {
            let (number, day) = number_and_day(&found.version)?;
            let chosen = found.clone();
            let row = press(
                ("nightly", i),
                SharedString::from(format!("Use nightly {number}")),
                theme,
            )
            .h(px(27.))
            .px(px(8.))
            .gap(px(10.))
            .rounded(px(6.))
            .child(wash(theme.raised, 6.))
            .child(div().relative().w(px(34.)).flex_none().child(number))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(found.change.clone()),
            )
            .child(div().relative().flex_none().text_color(theme.ink3).child(day));
            Some(row.on_click(cx.listener(move |this, _, _, cx| this.go_to_nightly(chosen.clone(), cx))))
        });
        div()
            .id("nightly-list")
            .mt(px(4.))
            .mx(px(-8.))
            .max_h(px(8. * 27.))
            .overflow_y_scroll()
            .children(rows)
    }

    fn show_nightlies(&mut self, cx: &mut Context<Self>) {
        self.nightlies = Nightlies::Asking;
        let asked = in_background(others, cx);
        cx.spawn(async move |this, cx| {
            let found = asked.await;
            // Fails only once the window has gone.
            let _ = this.update(cx, |this, cx| {
                this.nightlies = match found {
                    Some(Ok(all)) => Nightlies::Listed(all),
                    Some(Err(e)) => {
                        eprintln!("Couldn't get the list of nightlies: {e}");
                        Nightlies::Unknown
                    }
                    None => Nightlies::Unknown,
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Downloads another nightly. An older one would be replaced within the hour, so updating stops with it.
    pub(super) fn go_to_nightly(&mut self, chosen: Found, cx: &mut Context<Self>) {
        let Some(package) = chosen
            .package
            .filter(|_| !matches!(self.release, Release::Downloading(_)))
        else {
            return;
        };
        if Version::parse(VERSION).is_ok_and(|mine| chosen.version < mine) {
            self.settings.look_for_releases = false;
            self.save_settings_soon(cx);
        }
        self.nightlies = Nightlies::Hidden;
        self.release = self.download_release(chosen.version, package, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nightly_goes_by_its_number_and_day() {
        let read = |version: &str| number_and_day(&Version::parse(version).unwrap());
        let (number, day) = read("0.1.0-nightly.20261228.57").unwrap();
        assert_eq!((number.as_str(), day.as_str()), ("57", "28 December"));
        assert_eq!(read("0.1.0-nightly.20269999.57"), None);
        assert_eq!(read("0.1.0"), None);
    }
}
