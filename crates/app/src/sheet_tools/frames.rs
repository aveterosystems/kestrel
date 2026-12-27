//! Child sheets and their pins, and the corners of text boxes.

use std::sync::Arc;

use ecad_edit::schematic::{Command, New, NewSheet, SheetSource};
use ecad_model::{ChildSheet, HAlign, Label, LabelKind, Nm, Point, PortShape, Rect, TextStyle};
use ecad_nets::unescape;
use gpui::{Context, Window};

use crate::{
    drawings::schematic::GRID,
    editing::places::snapped,
    sheet_tools::{labels::usual_style, naming::Naming},
    workspace::Workspace,
};

/// How near the edge of a sheet a click is about a pin.
const EDGE: Nm = 900_000;
const ENDING: &str = ".kicad_sch";

impl Workspace {
    /// Puts a corner of a new sheet down, or a pin on the edge of one there is.
    pub(super) fn frame_pressed(&mut self, at: Point, window: &mut Window, cx: &mut Context<Self>) {
        if self.sheet_tools.corner.is_none()
            && let Some((child, place)) = self.edge_near(at)
        {
            return self.edge_pressed(child, place, window, cx);
        }
        if let Some(area) = self.area_clicked(at, cx) {
            self.ask_name(area.min, "", Naming::Sheet(area), window, cx);
        }
    }

    /// Puts a corner of a new text box down, and asks what it says once it has two.
    pub(super) fn box_pressed(&mut self, at: Point, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(area) = self.area_clicked(at, cx) {
            self.ask_name(area.min, "", Naming::Text(Some(area)), window, cx);
        }
    }

    /// The area between two clicks. `None` after the first one, and while the second one is too near it.
    fn area_clicked(&mut self, at: Point, cx: &mut Context<Self>) -> Option<Rect> {
        let corner = snapped(at, GRID);
        let Some(first) = self.sheet_tools.corner else {
            self.sheet_tools.corner = Some(corner);
            return None;
        };
        let area = Rect::around([first, corner]);
        let size = area.max - area.min;
        if size.x < 2 * GRID || size.y < 2 * GRID {
            self.flash("Too small. Click further away.", cx);
            return None;
        }
        self.sheet_tools.corner = None;
        Some(area)
    }

    /// The child sheet whose edge is at a place, and where on that edge a pin goes.
    pub(super) fn edge_near(&self, at: Point) -> Option<(u32, Point)> {
        let schematic = &self.design.schematic;
        let sheet = schematic.sheets.get(schematic.instances.get(self.sheet)?.sheet)?;
        let mut children = (0..).zip(sheet.children.iter());
        children.find_map(|(n, child)| Some((n, on_edge(child, at)?)))
    }

    /// Puts the next name of a child sheet that leads nowhere yet on its edge, and asks for one when none is left.
    fn edge_pressed(&mut self, child: u32, at: Point, window: &mut Window, cx: &mut Context<Self>) {
        let schematic = &self.design.schematic;
        let sheet = &schematic.sheets[schematic.instances[self.sheet].sheet];
        let frame = &sheet.children[child as usize];
        if frame.pins.iter().any(|pin| pin.at == at) {
            return self.flash("There's already a pin there.", cx);
        }
        let below = self.design.child(self.sheet, child);
        let below = below.map(|at| &schematic.sheets[schematic.instances[at].sheet]);
        let mut left: Vec<&Label> = below.map_or(vec![], |below| {
            let is_open = |l: &&Label| {
                matches!(l.kind, LabelKind::Hierarchical(_)) && !frame.pins.iter().any(|pin| pin.text == l.text)
            };
            below.labels.iter().filter(is_open).collect()
        });
        left.sort_by_key(|label| (label.at.y, label.at.x));
        let is_left = at.x == frame.at.x;
        let pin = |kind| Label {
            kind,
            text: "".into(),
            at,
            angle: 0.,
            style: TextStyle {
                h: if is_left { HAlign::Left } else { HAlign::Right },
                ..usual_style()
            },
            properties: vec![],
            src: None,
        };
        match left.first() {
            Some(label) => {
                let (pin, name) = (pin(label.kind), unescape(&label.text));
                self.add_sheet_pin(child, pin, &name, cx);
            }
            None => {
                let pin = pin(LabelKind::Hierarchical(PortShape::Bidirectional));
                self.ask_name(at, "", Naming::Pin(child, pin), window, cx);
            }
        }
    }

    pub(super) fn add_sheet_pin(&mut self, child: u32, pin: Label, name: &str, cx: &mut Context<Self>) -> bool {
        let pin = Label {
            text: name.into(),
            ..pin
        };
        let is_done = self.draft(&self.adding(New::SheetPin { child, pin }), cx).is_some();
        if is_done {
            self.flash(format!("Added the pin {name}."), cx);
        }
        is_done
    }

    /// Adds a child sheet. A name that ends as files do stands for a sheet of the project that is used once more.
    pub(super) fn add_sheet(&mut self, area: Rect, name: &str, cx: &mut Context<Self>) -> bool {
        let (name, source) = match name.strip_suffix(ENDING) {
            Some(stem) => {
                let sheets = &self.design.schematic.sheets;
                let known = sheets.iter().position(|sheet| &*sheet.file == name);
                let Some(known) = known else {
                    self.flash(format!("{name} isn't in this project."), cx);
                    return false;
                };
                (stem, SheetSource::Known(known as u32))
            }
            None => (name, SheetSource::New(self.new_file(name))),
        };
        let size = area.max - area.min;
        let new = NewSheet {
            on: self.design.schematic.instances[self.sheet].sheet as u32,
            at: area.min,
            size: (size.x, size.y),
            name: name.into(),
            source,
        };
        if self.draft(&Command::AddSheet(Box::new(new)), cx).is_none() {
            return false;
        }
        self.flash(format!("Added sheet {name}. Double-click to open it."), cx);
        true
    }

    /// The name of a file for a new sheet, which nothing in the project or on disk has.
    fn new_file(&self, name: &str) -> Arc<str> {
        let is_free = |file: &str| {
            let mut sheets = self.design.schematic.sheets.iter();
            let on_disk = self
                .design
                .schematic_file
                .as_ref()
                .is_some_and(|f| !f.has_room_for(file));
            !on_disk && !sheets.any(|sheet| sheet.file.eq_ignore_ascii_case(file))
        };
        let plain = file_stem(name);
        let numbered = (2..1000).map(|n| format!("{plain}_{n}{ENDING}"));
        let mut names = std::iter::once(format!("{plain}{ENDING}")).chain(numbered);
        // The engine refuses a name that is taken, should all of them be.
        names
            .find(|file| is_free(file))
            .unwrap_or(format!("{plain}{ENDING}"))
            .into()
    }
}

/// The name of a sheet as that of a file: small letters, figures and lines only.
fn file_stem(name: &str) -> String {
    let small = name.trim().to_lowercase();
    let words = small
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let stem = words.collect::<Vec<_>>().join("_");
    if stem.is_empty() { "sheet".into() } else { stem }
}

/// The place on the edge of a sheet that a pin near `at` takes, if it is near enough. The corners are for nobody.
fn on_edge(child: &ChildSheet, at: Point) -> Option<Point> {
    let (min, max) = (child.at, child.at + Point::new(child.size.0, child.size.1));
    let is_beside = |v: Nm, least: Nm, most: Nm| (least - EDGE..=most + EDGE).contains(&v);
    if !is_beside(at.x, min.x, max.x) || !is_beside(at.y, min.y, max.y) {
        return None;
    }
    let step = snapped(at, GRID);
    let on = |x: Nm, y: Nm| Point::new(x.clamp(min.x, max.x), y.clamp(min.y, max.y));
    let edges = [
        ((at.x - min.x).abs(), Point::new(min.x, on(at.x, step.y).y)),
        ((at.x - max.x).abs(), Point::new(max.x, on(at.x, step.y).y)),
        ((at.y - min.y).abs(), Point::new(on(step.x, at.y).x, min.y)),
        ((at.y - max.y).abs(), Point::new(on(step.x, at.y).x, max.y)),
    ];
    let (far, place) = edges.into_iter().min_by_key(|(far, _)| *far)?;
    let is_corner = [min.x, max.x].contains(&place.x) && [min.y, max.y].contains(&place.y);
    (far <= EDGE && !is_corner).then_some(place)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_gets_a_plain_file_name() {
        assert_eq!(file_stem("Power supply"), "power_supply");
        assert_eq!(file_stem(" USB-C / 5V "), "usb_c_5v");
        assert_eq!(file_stem("$%"), "sheet");
    }
}
