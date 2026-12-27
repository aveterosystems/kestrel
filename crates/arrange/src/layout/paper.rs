//! Finding room on the sheet for what has been drawn.

use ecad_model::*;
use ecad_nets::{Page, bodies};

use crate::squares::{Area, Cell};
use crate::symbols::{Body, SIZE, extent, label_room};

/// The room between two things that do not belong together, about a tenth of the width of an A4 sheet apart in all.
/// It is our own choice: IEC 61082-1 only asks that groups can be told apart.
pub(super) const APART: i32 = 6;
/// The frame that KiCad draws around a sheet, 12 mm from the edge, and a little air.
const FRAME: Nm = 14_000_000;
/// The title block from the lower right corner of the paper.
const TITLE: (Nm, Nm) = (122_000_000, 46_000_000);

/// The room on one sheet of paper.
#[derive(Clone, Debug)]
pub(super) struct Paper {
    /// What lies inside the frame.
    pub inside: Area,
    /// What is there already, with the room around it that everything keeps, and the title block.
    pub taken: Vec<Area>,
    /// Around what is there already, if anything is.
    pub standing: Option<Area>,
}

impl Paper {
    /// The paper of a sheet, or a larger one, with everything on it that takes room.
    pub fn new(size: (Nm, Nm), standing: &[Area]) -> Self {
        let (inside, title) = frame(size);
        Self {
            inside,
            taken: standing.iter().map(|a| a.grown(APART)).chain([title]).collect(),
            standing: standing.iter().copied().reduce(Area::union),
        }
    }

    pub fn is_free(&self, area: &Area) -> bool {
        !self.taken.iter().any(|taken| taken.meets(area))
    }

    /// How far to move something so that it lies free and as near as can be to another thing.
    pub fn nearest(&self, to: &Area, area: Area) -> Option<Cell> {
        let all = free(&self.inside, &self.taken, area.size()).map(|corner| corner - area.min);
        all.min_by_key(|by| (area.moved(*by).gap(to), by.y, by.x))
    }

    /// Puts things wherever there is room for one after another, from the upper left on.
    pub fn first_fit(&self, areas: &[Area], order: &[usize]) -> Option<Vec<Cell>> {
        let mut taken = self.taken.clone();
        let mut places = vec![Cell::default(); areas.len()];
        for &n in order {
            let by = free(&self.inside, &taken, areas[n].size()).next()? - areas[n].min;
            places[n] = by;
            taken.push(areas[n].moved(by).grown(APART));
        }
        Some(places)
    }
}

/// What lies inside the frame of a sheet, and its title block.
pub(crate) fn frame((w, h): (Nm, Nm)) -> (Area, Area) {
    let inside = Area {
        min: Cell::near(Point::new(FRAME, FRAME)),
        max: Cell::near(Point::new(w - FRAME, h - FRAME)),
    };
    let title = Area::under(Rect {
        min: Point::new(w - TITLE.0, h - TITLE.1),
        max: Point::new(w, h),
    });
    (inside, title)
}

/// The places, row by row, where something of a size lies free. Only those beside or below something else come into
/// question, which also lines things up.
fn free(inside: &Area, taken: &[Area], size: Cell) -> impl Iterator<Item = Cell> {
    let ends = |start: i32, end: i32, last: fn(&Area) -> i32| {
        let mut all: Vec<i32> = taken.iter().map(|a| last(a) + 1).chain([start]).collect();
        all.retain(|&v| v >= start && v <= end);
        all.sort_unstable();
        all.dedup();
        all
    };
    let columns = ends(inside.min.x, inside.max.x - size.x + 1, |a| a.max.x);
    let rows = ends(inside.min.y, inside.max.y - size.y + 1, |a| a.max.y);
    let is_free = move |at: &Cell| {
        let there = Area {
            min: *at,
            max: *at + size - Cell::new(1, 1),
        };
        !taken.iter().any(|area| area.meets(&there))
    };
    let all = rows
        .into_iter()
        .flat_map(move |y| columns.clone().into_iter().map(move |x| Cell::new(x, y)));
    all.filter(is_free)
}

/// The room that everything on a sheet takes but its wires.
pub(crate) fn solid(page: &Page, without: &[usize]) -> Vec<Rect> {
    let sheet = page.sheet();
    let mut all = Vec::new();
    for (_, symbol) in sheet.symbols.iter().enumerate().filter(|(n, _)| !without.contains(n)) {
        all.extend(body_rooms(page, symbol));
        all.extend(field_rooms(symbol));
    }
    all.extend(sheet.bus_entries.iter().map(|e| Rect::around([e.0, e.1])));
    all.extend(sheet.no_connects.iter().map(|&p| Rect::around([p])));
    all.extend(sheet.labels.iter().map(label_room));
    for child in sheet.children.iter() {
        let corner = Point::new(child.size.0, child.size.1);
        all.push(Rect::around([child.at, child.at + corner]).grown(SIZE));
    }
    for text in sheet.texts.iter().filter(|t| t.visible) {
        let size = text.boxed.map_or(Point::ZERO, |(w, h)| Point::new(w, h));
        all.push(extent(&text.text, text.at, text.angle, &text.style));
        all.push(Rect::around([text.at, text.at + size]));
    }
    for shape in sheet.shapes.iter() {
        let mut around = Rect::EMPTY;
        shape.kind.clone().each_point(|p| around.add(*p));
        all.push(around);
    }
    all
}

/// The body of a symbol and each of its pins.
pub(crate) fn body_rooms(page: &Page, symbol: &Symbol) -> Vec<Rect> {
    let sheet = page.sheet();
    let Some(def) = symbol.def.and_then(|d| sheet.library.get(d)) else {
        return Vec::new();
    };
    if bodies(sheet, symbol, page.unit(symbol)).next().is_none() {
        return Vec::new();
    }
    let body = Body::of(symbol, def, page.unit(symbol));
    let all = [body.shapes].into_iter().chain(body.pins.iter().map(|p| p.room));
    all.filter(|r| !r.is_empty()).collect()
}

/// Each field of a symbol that is shown.
pub(crate) fn field_rooms(symbol: &Symbol) -> impl Iterator<Item = Rect> {
    let shown = symbol.properties.iter().filter(|p| p.text.visible);
    let rooms = shown.map(|p| extent(&p.text.text, p.text.at, p.text.angle, &p.text.style));
    rooms.filter(|r| r.min.x < r.max.x)
}
