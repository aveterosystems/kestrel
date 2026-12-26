//! The popover that saves a version: what it will be called, what has changed since the last one, and where it goes.

use ecad_compare::{
    summary,
    versions::{Home, has_changed},
};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Task, Window, div, prelude::*, px};

use super::panel::figures;
use crate::{
    background::{in_background, on_few_cores},
    compare::{From, differences, read},
    editing::Then,
    layout::{Panel, Rect},
    overlays::Popover,
    simulate::lost,
    widgets::{button, field, heading, link, main_button},
    workspace::Workspace,
};

impl Workspace {
    /// Opens the popover, under `at` if something was pressed.
    pub(crate) fn ask_for_version(&mut self, at: Option<Rect>, window: &mut Window, cx: &mut Context<Self>) {
        if self.file.is_none() {
            return self.flash("Open a project first.", cx);
        }
        self.versions.since = None;
        self.open_popover(Popover::Version, at, window, cx);
        self.inputs.version.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        self.list_versions(cx);
        self.versions.lost.clear();
        self.versions.asking = Some([self.say_what_changed(cx), self.say_what_is_lost(cx)]);
    }

    /// Finds what has changed since the newest version, once the list is there.
    fn say_what_changed(&mut self, cx: &mut Context<Self>) -> Task<()> {
        let listing = self.versions.listing.take();
        cx.spawn(async move |this, cx| {
            if let Some(listing) = listing {
                listing.await;
            }
            let Ok(found) = this.update(cx, |this, cx| {
                let newest = this.versions.list.as_ref()?.first()?.clone();
                let design = this.design.clone();
                let (file, is_edited) = (this.file.clone()?, this.has_changes());
                let work = move || {
                    let found = read(&design, &From::Git(newest)).map(|earlier| differences(&design, &earlier))?;
                    Ok::<_, String>(match found.is_empty() {
                        false => summary(&found),
                        true if is_edited || has_changed(&file)? => "Settings changed".to_owned(),
                        true => "Nothing has changed since the last version.".to_owned(),
                    })
                };
                Some(in_background(work, cx))
            }) else {
                return;
            };
            let since = match found {
                None => "First version".to_owned(),
                Some(found) => match found.await {
                    Some(Ok(found)) => found,
                    _ => "Design changed".to_owned(),
                },
            };
            let _ = this.update(cx, |this, cx| {
                this.versions.since = Some(since);
                cx.notify();
            });
        })
    }

    /// Finds the voltage drop of the board on show, with the loads it has now.
    fn say_what_is_lost(&mut self, cx: &mut Context<Self>) -> Task<()> {
        let Some(setup) = self.simulation.loaded(&self.design) else {
            return Task::ready(());
        };
        let design = self.design.clone();
        let found = in_background(move || on_few_cores(|| lost(&design.board, setup)), cx);
        cx.spawn(async move |this, cx| {
            let found = found.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                this.versions.lost = found;
                cx.notify();
            });
        })
    }

    pub(crate) fn version_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.look_into_versions(cx);
        let theme = self.theme.clone();
        let note = |words: String| {
            div()
                .text_size(px(12.))
                .line_height(px(17.))
                .text_color(theme.ink3)
                .child(words)
        };
        let mut out = vec![
            heading("Save a version").into_any_element(),
            field(&self.inputs.version, &theme, window, cx).into_any_element(),
        ];
        let since = self.versions.since.clone();
        // Without words of the user's own the version goes by what has changed.
        let since = since.unwrap_or_else(|| "Comparing with the last version…".to_owned());
        out.push(note(since).mt(px(6.)).into_any_element());
        let newest = self.versions.list.as_ref().and_then(|list| list.first());
        let before = newest.and_then(|version| self.versions.looks.get(&version.id)?.as_ref().ok());
        if let Some(before) = before {
            let rows = figures(Some(before), |what| self.figure_now(what), &theme);
            out.push(div().mt(px(8.)).children(rows).into_any_element());
        }
        let refused = match &self.versions.home {
            Some(Err(why)) => Some(why.clone()),
            Some(Ok(Home::Detached)) => Some("Git isn't on a branch. Check one out first.".to_owned()),
            _ => None,
        };
        let place = match &self.versions.home {
            Some(Ok(Home::Nowhere)) => "Starts a git repository in the project's folder. Nothing is sent.".to_owned(),
            Some(Ok(Home::Branch(name))) => format!("Kept in git on this computer, on {name}. Nothing is sent."),
            _ => String::new(),
        };
        out.push(match &refused {
            Some(why) => note(why.clone()).mt(px(8.)).text_color(theme.err).into_any_element(),
            None => note(place).mt(px(8.)).into_any_element(),
        });
        let save = main_button("keepversion", "Save version", &theme).on_click(cx.listener(|this, _, window, cx| {
            this.save_version(window, cx);
        }));
        let save = if refused.is_some() {
            button("noversion", "Close", &theme)
                .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx)))
        } else {
            save
        };
        let earlier =
            link("earlierversions", "Earlier versions", &theme).on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
                this.change_layout(cx, |layout| layout.show(Panel::Versions, true));
            }));
        let buttons = div().mt(px(12.)).flex().items_center().justify_between();
        out.push(buttons.child(save).child(earlier).into_any_element());
        out
    }

    /// Takes the words of the popover, or what has changed, and saves the version under them.
    pub(crate) fn save_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.inputs.version.read(cx).value().trim().to_owned();
        let message = match (typed.is_empty(), &self.versions.since) {
            (false, _) => typed,
            (true, Some(since)) => since.clone(),
            (true, None) => "Design changed".to_owned(),
        };
        self.close_overlay(window, cx);
        self.save_first(Then::KeepVersion(message), window, cx);
    }
}
