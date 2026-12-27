//! Finding room on the sheet for what has been drawn.

use ecad_model::*;
use ecad_nets::{Page, bodies};

use crate::squares::{Area, Cell, STEP};
use crate::symbols::{Body, SIZE, extent, label_room};

/// The room between two things that do not belong together, about a tenth of the width of an A4 sheet apart in all.
/// It is our own choice: IEC 61082-1 only asks that groups can be told apart.
const APART: i32 = 6;
/// The frame that KiCad draws around a sheet, 12 mm from the edge, and a little air.
const FRAME: Nm = 14_000_000;
/// The title block from the lower right corner of the paper.
const TITLE: (Nm, Nm) = (122_000_000, 46_000_000);

/// The room on one sheet of paper.
#[derive(Clone, Debug)]
pub(crate) struct Paper {
    size: (Nm, Nm),
    taken: Vec<Area>,
}

/// A place for each patch, or the size of paper that would do.
pub(crate) type Places = Result<Vec<Cell>, (Nm, Nm)>;

impl Paper {
    /// The paper of a sheet with all that is on it but the symbols in `without`.
    pub fn of(page: &Page, without: &[usize]) -> Self {
        Self {
            size: ecad_nets::paper(&page.sheet().title.paper),
            taken: standing(page, without).into_iter().map(Area::under).collect(),
        }
    }

    /// Puts areas on the paper, from the upper left on, as it is read.
    pub fn place(&self, areas: &[Area]) -> Places {
        if let Some(places) = self.fit(areas, self.size) {
            return Ok(places);
        }
        let larger = ["A3", "A2", "A1", "A0"].map(ecad_nets::paper);
        let mut larger = larger.into_iter().filter(|s| s.0 > self.size.0 || s.1 > self.size.1);
        Err(larger.find(|&size| self.fit(areas, size).is_some()).unwrap_or_else(|| {
            let all: Nm = areas
                .iter()
                .map(|a| Nm::from((a.size().x + APART) * (a.size().y + APART)))
                .sum();
            let side = (all as f64 * 1.5).sqrt() * STEP as f64;
            ((side * 2f64.sqrt()) as Nm, side as Nm)
        }))
    }

    fn fit(&self, areas: &[Area], size: (Nm, Nm)) -> Option<Vec<Cell>> {
        let mut by_height: Vec<usize> = (0..areas.len()).collect();
        let in_order = by_height.clone();
        by_height.sort_by_key(|&n| std::cmp::Reverse(areas[n].size().y));
        [in_order, by_height]
            .iter()
            .find_map(|order| self.fit_in_order(areas, order, size))
    }

    fn fit_in_order(&self, areas: &[Area], order: &[usize], (w, h): (Nm, Nm)) -> Option<Vec<Cell>> {
        let inside = Area {
            min: Cell::near(Point::new(FRAME, FRAME)),
            max: Cell::near(Point::new(w - FRAME, h - FRAME)),
        };
        let title = Area::under(Rect {
            min: Point::new(w - TITLE.0, h - TITLE.1),
            max: Point::new(w, h),
        });
        let mut taken: Vec<Area> = self.taken.iter().map(|a| a.grown(APART)).collect();
        taken.push(title);
        let mut places = vec![Cell::default(); areas.len()];
        for &n in order {
            let size = areas[n].size();
            let corner = first_free(&inside, &taken, size)?;
            let there = areas[n].moved(corner - areas[n].min);
            places[n] = corner - areas[n].min;
            taken.push(there.grown(APART));
        }
        Some(places)
    }
}

/// The first place, row by row, where something of a size lies free. Only places beside or below something else
/// come into question, which also lines things up.
fn first_free(inside: &Area, taken: &[Area], size: Cell) -> Option<Cell> {
    let ends = |start: i32, end: i32, last: fn(&Area) -> i32| {
        let mut all: Vec<i32> = taken.iter().map(|a| last(a) + 1).chain([start]).collect();
        all.retain(|&v| v >= start && v <= end);
        all.sort_unstable();
        all.dedup();
        all
    };
    let columns = ends(inside.min.x, inside.max.x - size.x + 1, |a| a.max.x);
    let rows = ends(inside.min.y, inside.max.y - size.y + 1, |a| a.max.y);
    let is_free = |at: &Cell| {
        let there = Area {
            min: *at,
            max: *at + size - Cell::new(1, 1),
        };
        !taken.iter().any(|area| area.meets(&there))
    };
    rows.iter()
        .flat_map(|&y| columns.iter().map(move |&x| Cell::new(x, y)))
        .find(is_free)
}

/// The room that everything on a sheet takes.
pub(crate) fn standing(page: &Page, without: &[usize]) -> Vec<Rect> {
    let sheet = page.sheet();
    let mut all = Vec::new();
    for (_, symbol) in sheet.symbols.iter().enumerate().filter(|(n, _)| !without.contains(n)) {
        all.extend(body_rooms(page, symbol));
        all.extend(field_rooms(symbol));
    }
    all.extend(sheet.wires.iter().map(|w| Rect::around([w.start, w.end])));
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
