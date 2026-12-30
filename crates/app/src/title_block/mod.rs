//! The size of the page and the title block, of the board or of the sheet on show.
//!
//! Both stand in the properties while nothing is selected, as in Altium. A double-click on the title block of a sheet
//! goes there, as in KiCad.
//!
//! - `rows`: the two sections, with their boxes and lists
//! - `hops`: how wires cross, on all sheets
//! - `entered`: what comes of typing in a box

mod entered;
mod hops;
mod rows;

use std::time::{Duration, Instant};

use ecad_edit::{Command, PageSetting, TitleLine, schematic};
use ecad_model::{Point, Rect, Title, mm};
use ecad_nets::paper;
use gpui::{Context, Window};

use crate::{
    editing::typed::TypedBoxes,
    layout::{Panel, Part},
    workspace::{Selection, Workspace},
};

/// The names of the two sections.
const TITLE_BLOCK: &str = "Title block";
const PAGE: &str = "Page";

/// How long a section takes to open.
const OPENING: Duration = Duration::from_millis(280);

/// Whose page it is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PageOf {
    Board,
    /// A sheet by its place in the schematic, which all its uses share.
    Sheet(u32),
}

/// What a box is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum PageBox {
    Line(TitleLine),
    Width,
    Height,
}

#[derive(Default)]
pub(crate) struct TitleBlock {
    /// Each about a page as it was at some revision of its design.
    boxes: TypedBoxes<PageBox, (PageOf, u64)>,
    /// The first box was asked for, and can have the keyboard from then on. While its section opens it cannot.
    asked_for: Option<Instant>,
}

impl TitleBlock {
    /// Puts back what was typed and not entered.
    pub(crate) fn forget_typed(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.boxes.forget(window, cx);
    }
}

impl Workspace {
    /// The page that the properties are about. `None` without one.
    fn page_on_show(&self) -> Option<PageOf> {
        if self.in_library_editor() {
            None
        } else if self.sheet_active() {
            let sheet = self.design.schematic.instances.get(self.sheet)?.sheet;
            Some(PageOf::Sheet(sheet as u32))
        } else {
            self.design.has_board.then_some(PageOf::Board)
        }
    }

    fn title_of(&self, page: PageOf) -> Option<&Title> {
        match page {
            PageOf::Board => Some(&self.design.board.title),
            PageOf::Sheet(sheet) => Some(&self.design.schematic.sheets.get(sheet as usize)?.title),
        }
    }

    /// The sheets that are used, by their places in the schematic.
    fn sheets_in_use(&self) -> Vec<u32> {
        let mut sheets: Vec<u32> = self.design.schematic.instances.iter().map(|i| i.sheet as u32).collect();
        sheets.sort_unstable();
        sheets.dedup();
        sheets
    }

    /// Changes one thing about a page as one step, or says why not.
    fn set_page(&mut self, page: PageOf, to: PageSetting, cx: &mut Context<Self>) -> Result<(), String> {
        match page {
            PageOf::Board => {
                let command = Command::Page(to);
                command
                    .on(self.editing.history().board())
                    .map_err(|why| why.to_string())?;
                self.edit(&command, cx);
            }
            PageOf::Sheet(sheet) => {
                let sheets = vec![sheet];
                let command = schematic::Command::Page { sheets, to };
                command
                    .on(self.drafting.history().schematic())
                    .map_err(|why| why.to_string())?;
                self.draft(&command, cx);
            }
        }
        Ok(())
    }

    /// Goes to the title block in the properties, with the keyboard in its first box.
    pub(crate) fn open_title_block(&mut self, cx: &mut Context<Self>) {
        self.put_tool_away(cx);
        self.select(Selection::Nothing, false, cx);
        let is_shut = self.settings.layout.is_section_shut(TITLE_BLOCK);
        self.change_layout(cx, |layout| {
            layout.show(Panel::Props, true);
            for section in [TITLE_BLOCK, PAGE] {
                layout.leave_out(Part::Properties, section, false);
                if layout.is_section_shut(section) {
                    layout.toggle_section(section);
                }
            }
        });
        self.title_block.asked_for = Some(Instant::now() + if is_shut { OPENING } else { Duration::ZERO });
        cx.notify();
    }

    /// Puts the keyboard in the first box if that was asked for.
    fn go_to_title_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.title_block.asked_for {
            None => {}
            Some(ready) if Instant::now() < ready => window.request_animation_frame(),
            Some(_) => {
                self.title_block.asked_for = None;
                // It is at the end of the properties, which may be longer than the panel.
                self.scroll("props").scroll_to_bottom();
                self.title_block
                    .boxes
                    .focus(&PageBox::Line(TitleLine::Title), window, cx);
            }
        }
    }

    /// Whether a place on the sheet is inside its title block.
    pub(crate) fn is_on_title_block(&self, at: Point) -> bool {
        let Some(page @ PageOf::Sheet(_)) = self.page_on_show() else {
            return false;
        };
        let Some(title) = self.title_of(page) else { return false };
        let (width, height) = paper(&title.paper);
        // Its corners, from the lower right corner of the page.
        let from = |x: f64, y: f64| Point::new(width - mm(x), height - mm(y));
        Rect::around([from(120.0, 44.0), from(12.0, 12.0)]).contains(at)
    }
}
