//! The popover that picks the earlier version, and the work that compares with it.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    sync::Arc,
};

use ecad_compare::earlier::{self, Revision};
use gpui::{AnyElement, Context, IntoElement, ParentElement, PathPromptOptions, Styled, Window, div, prelude::*, px};

use super::{
    Comparing,
    work::{self, Earlier, From},
};
use crate::{
    layout::TableTab,
    overlays::Popover,
    widgets::{button, heading, press, wash},
    workspace::Workspace,
};

const FAULT: &str = "The design could not be compared, because of a fault in this program.";

impl Workspace {
    /// Opens the popover, and looks for the versions git keeps.
    pub(crate) fn ask_what_to_compare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mine = self
            .design
            .demands
            .board_file
            .clone()
            .or(self.design.demands.top_sheet.clone());
        let Some(mine) = mine else {
            return self.flash("Save the design first, then compare it.", cx);
        };
        self.compare.revisions = None;
        self.open_popover(Popover::Compare, None, window, cx);
        let found = cx.background_spawn(async move { earlier::revisions(&mine) });
        cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                this.compare.revisions = Some(found);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn compare_popover(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let note = |words: &'static str| div().py(px(6.)).text_color(theme.ink3).child(words).into_any_element();
        let mut out = vec![heading("Compare with an earlier version").into_any_element()];
        match &self.compare.revisions {
            None => out.push(note("Looking for versions in git…")),
            Some(found) if found.is_empty() => out.push(note("Git keeps no versions of this project.")),
            Some(found) => out.extend(found.iter().enumerate().map(|(i, r)| self.revision_row(i, r, cx))),
        }
        let file = button("comparefile", "Choose a file…", &theme)
            .mt(px(10.))
            .on_click(cx.listener(|this, _, window, cx| this.ask_for_earlier_file(window, cx)));
        out.push(file.into_any_element());
        if self.compare.comparing.is_some() {
            let stop = button("comparestop", "Stop comparing", &theme)
                .mt(px(6.))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.close_overlay(window, cx);
                    this.stop_comparing(cx);
                }));
            out.push(stop.into_any_element());
        }
        out
    }

    /// One version git keeps: its date and what it says.
    fn revision_row(&self, i: usize, revision: &Revision, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let picked = revision.clone();
        press(("revision", i), format!("Compare with {}", revision.subject), theme)
            .h(px(36.))
            .px(px(9.))
            .rounded(px(8.))
            .flex_col()
            .items_start()
            .justify_center()
            .child(wash(theme.raised, 8.))
            .child(div().relative().w_full().truncate().child(revision.subject.clone()))
            .child(
                div()
                    .relative()
                    .text_size(px(12.))
                    .text_color(theme.ink3)
                    .child(revision.date.clone()),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.close_overlay(window, cx);
                this.compare_with(From::Git(picked.clone()), window, cx);
            }))
            .into_any_element()
    }

    fn ask_for_earlier_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_overlay(window, cx);
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Compare".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = asked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update_in(cx, |this, window, cx| this.compare_with_file(path, window, cx));
        })
        .detach();
    }

    /// Compares with a board, schematic or project file, as the file dialogue gives it.
    pub(crate) fn compare_with_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.compare_with(From::File(path), window, cx);
    }

    fn compare_with(&mut self, from: From, window: &mut Window, cx: &mut Context<Self>) {
        let design = self.design.clone();
        let work = move || -> Result<(Earlier, Vec<_>), String> {
            let earlier = work::read(&design, &from)?;
            let found = work::differences(&design, &earlier);
            Ok((earlier, found))
        };
        let done = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)).ok() });
        let state = self.compare_state();
        self.compare.working = Some(cx.spawn_in(window, async move |this, cx| {
            let done = done.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.compare.working = None;
                match done {
                    None => this.flash(FAULT, cx),
                    Some(Err(why)) => this.flash(why, cx),
                    Some(Ok((earlier, found))) => this.compared(Arc::new(earlier), found, state, true, window, cx),
                }
            });
        }));
    }

    /// Takes the list in, and shows it when it is a new one.
    fn compared(
        &mut self,
        earlier: Arc<Earlier>,
        found: Vec<ecad_compare::Difference>,
        state: (u32, u64, u64),
        is_new: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if is_new {
            let words = match found.len() {
                0 => format!("Nothing has changed since {}.", earlier.name),
                1 => format!("1 change since {}.", earlier.name),
                n => format!("{n} changes since {}.", earlier.name),
            };
            self.flash(words, cx);
        }
        // After an edit the one looked at stays, as far as the list still reaches.
        let chosen = self
            .compare
            .comparing
            .as_ref()
            .filter(|_| !is_new)
            .and_then(|c| c.chosen);
        self.compare.comparing = Some(Comparing {
            earlier,
            chosen: chosen.filter(|&at| at < found.len()),
            differences: Arc::new(found),
            state,
        });
        self.compare.made += 1;
        if is_new {
            self.show_table(TableTab::Changes, window, cx);
        }
        cx.notify();
    }

    /// Beside the filter of the list: what it is compared with, and the buttons to compare with another or stop.
    pub(crate) fn comparison_head(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(comparing) = &self.compare.comparing else {
            return vec![
                self.command_button("compare", "Compare…", cx)
                    .flex_none()
                    .into_any_element(),
            ];
        };
        let note = div().flex_none().px(px(9.)).text_color(self.theme.ink2);
        let stop = button("stopcomparing", "Stop", &self.theme)
            .flex_none()
            .on_click(cx.listener(|this, _, _, cx| this.stop_comparing(cx)));
        vec![
            note.child(format!("Since {}", comparing.against())).into_any_element(),
            self.command_button("compare", "Compare…", cx)
                .flex_none()
                .into_any_element(),
            stop.into_any_element(),
        ]
    }

    pub(crate) fn stop_comparing(&mut self, cx: &mut Context<Self>) {
        self.compare.comparing = None;
        self.compare.working = None;
        self.compare.made += 1;
        cx.notify();
    }

    /// What the comparison goes by: another design, or any edit of this one, needs another.
    pub(crate) fn compare_state(&self) -> (u32, u64, u64) {
        (self.edition, self.editing.revision, self.drafting.revision)
    }

    /// Compares again after an edit, with the same earlier version. Another design ends the comparison.
    pub(crate) fn keep_comparison(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.compare_state();
        let Some(comparing) = &self.compare.comparing else {
            return;
        };
        if comparing.state == state || self.compare.working.is_some() {
            return;
        }
        if comparing.state.0 != state.0 {
            return self.stop_comparing(cx);
        }
        let (design, earlier) = (self.design.clone(), comparing.earlier.clone());
        let again = earlier.clone();
        let done =
            cx.background_spawn(
                async move { catch_unwind(AssertUnwindSafe(|| work::differences(&design, &again))).ok() },
            );
        self.compare.working = Some(cx.spawn_in(window, async move |this, cx| {
            let done = done.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.compare.working = None;
                match done {
                    Some(found) => this.compared(earlier, found, state, false, window, cx),
                    None => this.flash(FAULT, cx),
                }
            });
        }));
    }
}
