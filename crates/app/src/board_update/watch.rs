//! Noticing that another program has changed the schematic, reading it again, and offering to update the board.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
    time::Duration,
};

use gpui::{AppContext, Context, Div, ParentElement, Stateful, Styled, div, prelude::*, px};

use crate::{
    checks::Set,
    design::{
        Design,
        open::open_with,
        sheet_files::{SheetFiles, SheetsAgain, read_whole},
    },
    widgets::{press, wash},
    workspace::{Selection, Workspace},
};

/// How often the files are looked at.
const EVERY: Duration = Duration::from_secs(2);

/// What came of reading the schematic again.
enum Again {
    Sheets(Box<SheetsAgain>),
    /// Without a board to look at, all that is shown goes by the schematic.
    Whole(Box<Design>),
}

impl Workspace {
    /// Forgets the schematic of the last design, and looks at the files of this one from now on.
    pub(crate) fn watch_new_schematic(&mut self, cx: &mut Context<Self>) {
        self.board_update.is_offered = false;
        self.watch_schematic(cx);
    }

    /// Looks at the files of the schematic from now on, until they change.
    fn watch_schematic(&mut self, cx: &mut Context<Self>) {
        self.board_update.watching = None;
        let files = self.design.sheet_files.clone();
        if files.is_empty() {
            return;
        }
        self.board_update.watching = Some(cx.spawn(async move |this, cx| {
            let mut last = files.clone();
            let still = loop {
                cx.background_executor().timer(EVERY).await;
                let known = files.clone();
                let now = Arc::new(cx.background_spawn(async move { known.now() }).await);
                // A program writes one sheet after the other, so they have to be still for a while.
                if now != files && now == last {
                    break now;
                }
                last = now;
            };
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| this.read_schematic_again(still, cx));
        }));
    }

    /// `files` is what they are known by now.
    fn read_schematic_again(&mut self, files: Arc<SheetFiles>, cx: &mut Context<Self>) {
        let state = self.update_state();
        let design = self.design.clone();
        let (file, by) = (self.file.clone(), self.board_update.matching());
        let work = move || match file.filter(|_| !design.has_board) {
            Some(file) => read_whole(&design.demands)
                .and_then(|_| open_with(&file, None))
                .map(|design| Again::Whole(Box::new(design))),
            None => SheetsAgain::read(&design.demands, &design.board, by).map(|sheets| Again::Sheets(Box::new(sheets))),
        };
        let read = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)) });
        self.board_update.watching = Some(cx.spawn(async move |this, cx| {
            let read = read
                .await
                .unwrap_or_else(|_| Err("There is a fault in this program.".into()));
            let _ = this.update(cx, |this, cx| {
                // The next look finds the files changed again, and by then the board may be left alone.
                let is_busy = this.update_state() != state || this.editing.carried.is_some() || this.shows_update();
                match read {
                    Ok(_) if is_busy => this.watch_schematic(cx),
                    Ok(again) => this.take_schematic(again, cx),
                    Err(why) => this.schematic_unread(&why, files, cx),
                }
            });
        }));
    }

    /// Goes over to the schematic as it is now. The board stays as it is.
    fn take_schematic(&mut self, again: Again, cx: &mut Context<Self>) {
        let sheet = self.sheet;
        match again {
            Again::Whole(design) => {
                let can_update = !design.schematic.instances.is_empty() && design.file.is_some();
                let file = self.file.clone();
                self.set_design(*design, file, cx);
                self.board_update.is_offered = can_update;
            }
            Again::Sheets(again) => {
                self.board_update.is_offered = again.differences > 0;
                if matches!(self.selection, Selection::Drawn(_)) {
                    self.select(Selection::Nothing, true, cx);
                }
                self.schematic_changed(*again, cx);
                self.watch_schematic(cx);
            }
        }
        // The same sheet as before, unless it is gone.
        let sheets = self.design.sheets.len();
        self.set_sheet(sheet.min(sheets.saturating_sub(1)), cx);
        if !matches!(self.checks.of(Set::Schematic).state, crate::checks::State::Never) {
            self.run_checks(Set::Schematic, cx);
        }
        cx.notify();
    }

    fn schematic_unread(&mut self, why: &str, sheet_files: Arc<SheetFiles>, cx: &mut Context<Self>) {
        self.flash(
            format!("The schematic was changed, but could not be read again. {why}"),
            cx,
        );
        // Once is enough. It is tried again when the files change the next time.
        self.design = Arc::new(Design {
            sheet_files,
            ..(*self.design).clone()
        });
        self.watch_schematic(cx);
    }

    /// The quiet offer to update the board, in the line at the foot of the window.
    pub(crate) fn update_offer(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let theme = &self.theme;
        let over = theme.ink;
        self.board_update.is_offered.then(|| {
            press("offer", "The schematic has changed. Update the board", theme)
                .debug_selector(|| "update offer".into())
                .h(px(23.))
                .px(px(9.))
                .rounded(px(6.))
                .text_color(theme.gold_text)
                .hover(move |s| s.text_color(over))
                .child(wash(theme.raised, 6.))
                .child(div().relative().child("Schematic changed, update board"))
                .on_click(cx.listener(|this, _, window, cx| this.run("update", window, cx)))
        })
    }
}
