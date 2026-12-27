//! How lines and shapes on a sheet look: what is so now of those that are selected or of the next one, and changing
//! one thing about that.

use ecad_edit::schematic::{Command, Setting, SheetItem};
use ecad_model::{LineStyle, Nm, SchFill, SchShape, ShapeKind, Sheet};
use ecad_nets::Item;
use gpui::Context;

use super::texts::TEXT_BOX;
use crate::workspace::Workspace;

/// The width of a line that isn't there, as KiCad writes it. It counts in steps of 100 nm on a sheet, and less would be
/// 0 to it, the usual width.
const NO_LINE: Nm = -100;

/// How the line and the inside of a shape are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Looks {
    /// Zero is the usual width, and less is no line at all.
    pub width: Nm,
    pub style: LineStyle,
    pub colour: Option<[u8; 4]>,
    pub fill: SchFill,
}

/// One thing about how shapes look, and what it becomes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Look {
    Width(Nm),
    Style(LineStyle),
    /// Only its inside is seen.
    NoLine,
    /// `None` is the usual colour.
    Colour(Option<u32>),
    Fill(SchFill),
}

/// A drawing that is selected.
pub(super) struct Chosen {
    pub item: SheetItem,
    pub looks: Looks,
    pub has_inside: bool,
}

impl Looks {
    fn of(shape: &SchShape) -> Self {
        Self {
            width: shape.width,
            style: shape.style,
            colour: shape.colour,
            fill: shape.fill,
        }
    }

    /// A new shape that looks so. One without an inside isn't filled.
    pub fn of_new(self, kind: ShapeKind) -> SchShape {
        let looks = if has_inside(&kind) {
            self
        } else {
            self.with(Look::Fill(SchFill::None))
        };
        SchShape {
            kind,
            width: looks.width,
            style: looks.style,
            fill: looks.fill,
            colour: looks.colour,
            src: None,
        }
    }

    /// The same with one thing changed. Something of it is always left to see.
    pub fn with(mut self, look: Look) -> Self {
        match look {
            Look::Width(width) => self.width = width,
            Look::Style(style) => (self.style, self.width) = (style, self.width.max(0)),
            Look::NoLine if self.fill == SchFill::None => {}
            Look::NoLine => self.width = NO_LINE,
            Look::Colour(colour) => self.colour = colour.map(opaque),
            Look::Fill(SchFill::None) => (self.fill, self.width) = (SchFill::None, self.width.max(0)),
            Look::Fill(fill) => self.fill = fill,
        }
        self
    }

    /// The settings that make this of something that looks like `old`.
    fn settings(self, old: Self) -> impl Iterator<Item = Setting> {
        let is_line = (self.width, self.style, self.colour) != (old.width, old.style, old.colour);
        let line = is_line.then_some(Setting::Line {
            width: self.width,
            style: self.style,
            colour: self.colour,
        });
        let fill = (self.fill != old.fill).then_some(Setting::Fill(self.fill));
        line.into_iter().chain(fill)
    }
}

impl Workspace {
    /// The drawings that are selected, and the boxes round texts.
    pub(super) fn chosen_shapes(&self) -> Vec<Chosen> {
        let mut seen = vec![];
        let mut chosen = vec![];
        for SheetItem { sheet: at, item } in self.chosen_on_sheets() {
            let Some(sheet) = self.design.schematic.sheets.get(at as usize) else {
                continue;
            };
            let Some(n) = shape_of(sheet, item) else { continue };
            let shape = &sheet.shapes[n as usize];
            if seen.contains(&(at, shape.src)) {
                continue;
            }
            seen.push((at, shape.src));
            chosen.push(Chosen {
                item: SheetItem {
                    sheet: at,
                    item: Item::Shape(n),
                },
                looks: Looks::of(shape),
                has_inside: has_inside(&shape.kind),
            });
        }
        chosen
    }

    /// Changes one thing about the drawings that are selected, as one step, and about the next one while the tool is
    /// in hand. A slider on its way gives many changes, which are one step.
    pub(crate) fn give_look(&mut self, look: Look, by_slider: bool, cx: &mut Context<Self>) {
        let chosen = self.chosen_shapes();
        if let Some(next) = self.next_looks() {
            let next = next.with(look);
            match self.tool {
                TEXT_BOX => self.sheet_shapes.next_texts.looks = next,
                _ => self.sheet_shapes.next = next,
            }
            cx.notify();
        }
        let fills = matches!(look, Look::Fill(_));
        let list: Vec<(SheetItem, Setting)> = chosen
            .iter()
            .filter(|one| !fills || one.has_inside)
            .flat_map(|one| {
                let settings = one.looks.with(look).settings(one.looks);
                settings.map(|to| (one.item, to))
            })
            .collect();
        self.set_each(list, by_slider, cx);
    }

    /// How the next shape or text box will look, while the tool for it is in hand.
    pub(super) fn next_looks(&self) -> Option<Looks> {
        match self.tool {
            TEXT_BOX if self.places_text() => Some(self.sheet_shapes.next_texts.looks),
            _ => self.draws_sheet_shape().then_some(self.sheet_shapes.next),
        }
    }

    /// Changes something about each of these, as one step.
    pub(super) fn set_each(&mut self, list: Vec<(SheetItem, Setting)>, by_slider: bool, cx: &mut Context<Self>) {
        let Some((_, first)) = list.first() else { return };
        let command = if list.iter().all(|(_, to)| to == first) {
            Command::Set {
                items: list.iter().map(|(item, _)| *item).collect(),
                to: first.clone(),
            }
        } else {
            Command::Replace(list)
        };
        if by_slider {
            self.draft_by_key(&command, cx);
        } else {
            self.draft(&command, cx);
        }
    }
}

/// Whether a shape goes round something that can be filled.
fn has_inside(kind: &ShapeKind) -> bool {
    matches!(
        kind,
        ShapeKind::Circle { .. } | ShapeKind::Rect { .. } | ShapeKind::Polygon(_)
    )
}

/// The shape that something on a sheet is or has round it. None for a table, whose lines can't be changed yet.
fn shape_of(sheet: &Sheet, item: Item) -> Option<u32> {
    let src = match item {
        Item::Shape(n) => sheet.shapes.get(n as usize)?.src,
        Item::Text(n) => sheet.texts.get(n as usize)?.src,
        _ => return None,
    };
    let mut own = (0..).zip(sheet.shapes.iter()).filter(|(_, shape)| shape.src == src);
    let (first, _) = own.next()?;
    let is_table = own.next().is_some() && sheet.texts.iter().any(|text| text.src == src);
    (!is_table).then_some(first)
}

pub(crate) fn opaque(colour: u32) -> [u8; 4] {
    let [_, red, green, blue] = colour.to_be_bytes();
    [red, green, blue, 255]
}

/// A colour as it is chosen, without how much shows through it.
pub(super) fn plain([red, green, blue, _]: [u8; 4]) -> u32 {
    u32::from_be_bytes([0, red, green, blue])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn something_of_a_shape_is_always_seen() {
        let filled = Looks::default().with(Look::Fill(SchFill::Outline));
        let bare = filled.with(Look::NoLine);
        assert_eq!(bare.width, NO_LINE);
        assert_eq!(bare.with(Look::Fill(SchFill::None)).width, 0);
        assert_eq!(Looks::default().with(Look::NoLine).width, 0);
        assert_eq!(bare.with(Look::Style(LineStyle::Dot)).width, 0);
    }

    #[test]
    fn a_colour_is_the_same_there_and_back() {
        assert_eq!(opaque(0xe5484d), [0xe5, 0x48, 0x4d, 255]);
        assert_eq!(plain(opaque(0xe5484d)), 0xe5484d);
    }
}
