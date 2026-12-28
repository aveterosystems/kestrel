//! Finding room on the sheet for what has been drawn.

use ecad_model::*;
use ecad_nets::{Page, bodies};

use crate::circuit::Reading;
use crate::squares::{Area, Cell, STEP, Way};
use crate::symbols::{Body, SIZE, extent, label_room};

/// The room between two things that do not belong together, about a tenth of the width of an A4 sheet apart in all.
/// It is our own choice: IEC 61082-1 only asks that groups can be told apart.
pub(super) const APART: i32 = 6;
/// The same where there is little room.
pub(super) const CLOSE: i32 = 3;
/// The frame that KiCad draws around a sheet, 12 mm from the edge, and a little air.
const FRAME: Nm = 14_000_000;
/// The title block from the lower right corner of the paper.
const TITLE: (Nm, Nm) = (122_000_000, 46_000_000);

/// The room on one sheet of paper, or in a section of it.
#[derive(Clone, Debug)]
pub(super) struct Paper {
    /// The box that everything has to be in.
    pub inside: Area,
    /// What is there already, with the room around it that everything keeps, and what doesn't belong to the paper.
    pub taken: Vec<Area>,
    /// What is there already, as it is.
    there: Vec<Area>,
    /// What isn't paper to draw on.
    outside: Vec<Area>,
    /// Around what is there already, if anything is that others should stand beside.
    pub standing: Option<Area>,
    /// The room between two things.
    pub apart: i32,
}

/// The most corners where a drawing is tried to begin.
const CORNERS: usize = 60;

impl Paper {
    /// Paper with everything on it that takes room. `is_beside` says whether others should stand beside all of that.
    pub fn new(inside: Area, there: &[Area], outside: impl IntoIterator<Item = Area>, is_beside: bool) -> Self {
        let around = there.iter().copied().reduce(Area::union);
        let paper = Self {
            inside,
            taken: Vec::new(),
            there: there.iter().copied().filter(|area| area.meets(&inside)).collect(),
            outside: outside.into_iter().filter(|area| area.meets(&inside)).collect(),
            standing: around.filter(|_| is_beside),
            apart: APART,
        };
        paper.apart(APART)
    }

    /// The same with another room between two things.
    pub fn apart(&self, apart: i32) -> Self {
        let there = self.there.iter().map(|area| area.grown(apart));
        Self {
            taken: there.chain(self.outside.iter().copied()).collect(),
            apart,
            ..self.clone()
        }
    }

    /// Notes that something has its place.
    pub fn add(&mut self, area: Area) {
        self.taken.push(area.grown(self.apart));
        self.standing = self.standing.map(|there| there.union(area));
    }

    /// Where a whole drawing can begin, from the upper left on: beside and below what is there.
    pub fn corners(&self) -> Vec<Cell> {
        let mut all: Vec<Cell> = free(&self.inside, &self.taken, Cell::new(1, 1)).collect();
        all.sort_by_key(|corner| (corner.x + corner.y, corner.y));
        all.truncate(CORNERS);
        all
    }

    pub fn is_free(&self, area: &Area) -> bool {
        !self.taken.iter().any(|taken| taken.meets(area))
    }

    /// How far to move something so that it lies free and as near as can be to another thing.
    pub fn nearest(&self, to: &Area, area: Area) -> Option<Cell> {
        let all = free(&self.inside, &self.taken, area.size()).map(|corner| corner - area.min);
        // Right where it was is best of all.
        let middle = |area: Area| Cell::new(area.min.x.midpoint(area.max.x), area.min.y.midpoint(area.max.y));
        let same = middle(*to) - middle(area);
        let is_free = |by: &Cell| self.inside.holds(&area.moved(*by)) && self.is_free(&area.moved(*by));
        let all = all.chain([same].into_iter().filter(is_free));
        all.min_by_key(|by| {
            let there = area.moved(*by);
            (there.gap(to), middle(there).steps_to(middle(*to)), by.y, by.x)
        })
    }

    /// Puts things wherever there is room for one after another, from the upper left on.
    pub fn first_fit(&self, areas: &[Area], order: &[usize]) -> Option<Vec<Cell>> {
        let mut taken = self.taken.clone();
        let mut places = vec![Cell::default(); areas.len()];
        for &n in order {
            let by = free(&self.inside, &taken, areas[n].size()).next()? - areas[n].min;
            places[n] = by;
            taken.push(areas[n].moved(by).grown(self.apart));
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

/// The room that everything on a sheet takes but its wires, without what is drawn again and the texts that go with it.
pub(crate) fn solid(page: &Page, reading: &Reading) -> Vec<Rect> {
    let sheet = page.sheet();
    let mut all = Vec::new();
    let symbols = sheet.symbols.iter().enumerate();
    for (_, symbol) in symbols.filter(|(n, _)| !reading.loose.chosen.contains(n)) {
        all.extend(body_rooms(page, symbol));
        all.extend(field_rooms(symbol));
    }
    all.extend(sheet.bus_entries.iter().map(|e| Rect::around([e.0, e.1])));
    // With the arms of the cross on both sides.
    all.extend(sheet.no_connects.iter().map(|&p| Rect::around([p]).grown(STEP)));
    all.extend(sheet.labels.iter().map(label_room));
    for child in sheet.children.iter() {
        let corner = Point::new(child.size.0, child.size.1);
        all.push(Rect::around([child.at, child.at + corner]).grown(SIZE));
    }
    let moves = |n: usize| reading.carried.contains(&n) || reading.notes.iter().any(|note| note.texts.contains(&n));
    let texts = sheet.texts.iter().enumerate();
    for (_, text) in texts.filter(|(n, text)| text.visible && !moves(*n)) {
        all.push(extent(&text.text, text.at, text.angle, &text.style));
    }
    all
}

/// The room of all shapes, boxes, pictures and tables.
pub(crate) fn shapes(page: &Page) -> Vec<Rect> {
    let sheet = page.sheet();
    let boxes = sheet.texts.iter().filter_map(|text| Some((text.at, text.boxed?)));
    let boxes = boxes.map(|(at, (w, h))| Rect::around([at, at + Point::new(w, h)]));
    let shapes = sheet.shapes.iter().flat_map(|shape| shape_rooms(&shape.kind));
    let pictures = sheet.pictures.iter().map(Picture::area);
    let tables = sheet.tables.iter().map(Table::area);
    shapes.chain(boxes).chain(pictures).chain(tables).collect()
}

/// The same, but only the four sides of an empty frame, as there may be something in it.
pub(crate) fn lines(page: &Page) -> Vec<Rect> {
    let sheet = page.sheet();
    let is_frame = |shape: &SchShape| matches!(shape.kind, ShapeKind::Rect { .. }) && shape.fill == SchFill::None;
    let (frames, others): (Vec<&SchShape>, Vec<&SchShape>) = sheet.shapes.iter().partition(|shape| is_frame(shape));
    let sides = frames.iter().flat_map(|shape| shape_rooms(&shape.kind)).flat_map(|r| {
        let (a, b) = (Point::new(r.max.x, r.min.y), Point::new(r.min.x, r.max.y));
        [[r.min, a], [a, r.max], [r.max, b], [b, r.min]].map(Rect::around)
    });
    let boxes = sheet.texts.iter().filter_map(|text| Some((text.at, text.boxed?)));
    let boxes = boxes.map(|(at, (w, h))| Rect::around([at, at + Point::new(w, h)]));
    let others = others.iter().flat_map(|shape| shape_rooms(&shape.kind));
    sides.chain(others).chain(boxes).collect()
}

/// The room of a shape. An open line only takes that of its pieces.
pub(crate) fn shape_rooms(shape: &ShapeKind) -> Vec<Rect> {
    match shape {
        ShapeKind::Polygon(rings) if rings.iter().all(|ring| ring.first() != ring.last()) => {
            let pieces = rings.iter().flat_map(|ring| ring.windows(2));
            pieces.map(|two| Rect::around(two.iter().copied())).collect()
        }
        ShapeKind::Circle { centre, radius } => vec![Rect::around([*centre]).grown(*radius)],
        other => {
            let mut around = Rect::EMPTY;
            other.clone().each_point(|p| around.add(*p));
            vec![around]
        }
    }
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
    let mut body = Body::of(symbol, def, page.unit(symbol));
    if let ([pin], true) = (&body.pins[..], def.power) {
        body.shapes = off_the_pin(body.shapes, pin.at);
    }
    let all = [body.shapes].into_iter().chain(body.pins.iter().map(|p| p.room));
    all.filter(|r| !r.is_empty()).collect()
}

/// The symbol of a supply without the place of its pin, from where wires may go on.
fn off_the_pin(mut r: Rect, pin: Point) -> Rect {
    const AWAY: Nm = STEP / 2;
    match Way::towards(Point::new(r.min.x.midpoint(r.max.x), r.min.y.midpoint(r.max.y)) - pin) {
        Way::Up => r.max.y = r.max.y.min(pin.y - AWAY),
        Way::Down => r.min.y = r.min.y.max(pin.y + AWAY),
        Way::Left => r.max.x = r.max.x.min(pin.x - AWAY),
        Way::Right => r.min.x = r.min.x.max(pin.x + AWAY),
    }
    r
}

/// Each field of a symbol that is shown.
pub(crate) fn field_rooms(symbol: &Symbol) -> impl Iterator<Item = Rect> {
    let shown = symbol.properties.iter().filter(|p| p.text.visible);
    let rooms = shown.map(|p| extent(&p.text.text, p.text.at, p.text.angle, &p.text.style));
    rooms.filter(|r| r.min.x < r.max.x)
}
