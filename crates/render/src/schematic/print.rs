//! One use of a sheet as plain lines, areas, texts and pictures from the bottom up, for a PDF or a printer. It is drawn by the
//! same code as the screen, so the two cannot differ.

use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Nets, Page};

use super::{
    draw,
    letters::{self, Lettering, Placed, Set},
    net_signs::NetSigns,
    painter::{Level, Painter},
    style::SheetStyle,
};
use crate::geometry::Solid;

/// Everything on one use of a sheet, with its frame and title block.
pub struct SheetPrint {
    /// Width and height of the paper.
    pub paper: (Nm, Nm),
    /// From the bottom up.
    pub marks: Vec<Printed>,
    /// The box of each child sheet, with the place in [`Schematic::instances`] of the use it leads to.
    pub links: Vec<(Rect, usize)>,
}

/// One thing drawn. Colours are those of [`SheetTheme::paint`](super::SheetTheme::paint).
pub enum Printed {
    Solid { solid: Solid, colour: u32 },
    Text(PrintedText),
    Picture(Picture),
}

/// A text in IBM Plex Sans Condensed.
pub struct PrintedText {
    pub colour: u32,
    /// The semi-bold weight.
    pub bold: bool,
    /// Drawn in KiCad's strokes, so its letters are there to be found and not to be seen.
    pub hidden: bool,
    /// How far letters lean for each step up.
    pub lean: f64,
    /// Where the text's own 0, 0 is on the sheet.
    pub origin: Point,
    /// Which way its own x and y go on the sheet, each of length 1.
    pub axes: [[f64; 2]; 2],
    /// Letters and spaces in reading order, around the text's own 0, 0.
    pub letters: Vec<Placed>,
}

impl SheetPrint {
    /// `None` when there is no such use of a sheet. `nets` are those of the same schematic.
    pub fn new(schematic: &Schematic, instance: usize, nets: &Arc<Nets>, style: SheetStyle) -> Option<Self> {
        let drawn = style.apply(schematic, instance, Some(nets));
        let page = Page {
            nets: Some(nets),
            ..Page::new(&drawn, instance)?
        };
        let (w, h) = ecad_nets::paper(&page.sheet().title.paper);
        let mut p = Painter::new(Point::new(w / 2, h / 2), style.lettering);
        p.signs = NetSigns::of(&style, &page);
        p.printed = Some(vec![]);
        draw::frame(&mut p, &page);
        draw::sheet(&mut p, &page);
        draw::pair_flags(&mut p, &page);
        let mut marks = p.printed.take().unwrap_or_default();
        // The screen puts what lies over what in the same order.
        marks.sort_by_key(|(level, _)| *level);
        Some(Self {
            paper: (w, h),
            marks: marks.into_iter().map(|(_, mark)| mark).collect(),
            links: links(schematic, instance),
        })
    }
}

/// The boxes of the child sheets of a use, and the uses they lead to.
fn links(schematic: &Schematic, instance: usize) -> Vec<(Rect, usize)> {
    let Some(sheet) = schematic
        .instances
        .get(instance)
        .and_then(|i| schematic.sheets.get(i.sheet))
    else {
        return vec![];
    };
    let below = |uuid: &str| {
        let mut uses = schematic.instances.iter().enumerate();
        uses.find(|(_, i)| i.parent == Some(instance) && i.path.rsplit('/').next() == Some(uuid))
            .map(|(n, _)| n)
    };
    let link = |child: &ChildSheet| {
        let area = Rect::around([child.at, child.at + Point::new(child.size.0, child.size.1)]);
        Some((area, below(&child.uuid)?))
    };
    sheet.children.iter().filter_map(link).collect()
}

impl Painter {
    /// Keeps a text for a PDF. `set` is what is drawn of it.
    pub(super) fn print_words(&mut self, colour: u32, text: &str, style: &TextStyle, at: Point, angle: f64, set: &Set) {
        let in_strokes = self.lettering == Lettering::KiCad;
        let found = in_strokes.then(|| letters::set(text, style)).flatten();
        let set = found.as_ref().unwrap_or(set);
        let mut letters: Vec<Placed> = set.letters.iter().chain(&set.spaces).map(Placed::clone).collect();
        letters.sort_by(|a, b| a.at[1].total_cmp(&b.at[1]).then(a.at[0].total_cmp(&b.at[0])));
        if letters.is_empty() {
            return;
        }
        let axis = |x: Nm, y: Nm| {
            let p = Point::new(x, y).rotated(angle);
            [p.x as f64 / 1e6, p.y as f64 / 1e6]
        };
        let text = PrintedText {
            colour,
            bold: style.bold,
            hidden: in_strokes,
            lean: set.lean,
            origin: at,
            axes: [axis(1_000_000, 0), axis(0, 1_000_000)],
            letters,
        };
        if let Some(printed) = &mut self.printed {
            printed.push((Level::Letters, Printed::Text(text)));
        }
    }
}
