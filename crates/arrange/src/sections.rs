//! The sections of a sheet: lines and frames that somebody drew on it divide the paper, and each part stays in the
//! section where it was put.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::Page;

use crate::layout::{body_rooms, frame};
use crate::squares::{Area, Cell, STEP};
use crate::symbols::{SIZE, extent};

/// How far from the middle of a part its section is looked for, if a line runs right there.
const NEAR: i32 = 10;
/// How far below a part a text is still about it, 10 mm.
const CAPTION: i32 = 8;

/// The sections of a sheet with parts in them that are drawn again.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sections {
    /// The drawn lines.
    walls: Vec<Area>,
    /// A crossing in each section.
    seeds: Vec<Cell>,
    rooms: Vec<Inside>,
    /// Where each section begins below its title, if it has one.
    tops: Vec<i32>,
    /// Titles of groups inside sections, by their places among the texts of the sheet.
    titles: Vec<usize>,
    /// Texts that look like titles but stand right below a part, as a word on it.
    captions: Vec<usize>,
    /// Which section each part is in, by its uuid.
    of: HashMap<Arc<str>, usize>,
}

/// The room of a section on some paper.
#[derive(Clone, Debug)]
pub(crate) struct Region {
    /// The box around it.
    pub inside: Area,
    /// What of the box isn't in the section.
    pub outside: Vec<Area>,
}

impl Sections {
    /// The sections with the symbols in `again`.
    pub fn of(page: &Page, again: &BTreeSet<usize>) -> Self {
        let sheet = page.sheet();
        let mut own = Self {
            walls: walls(sheet),
            captions: captions(page),
            ..Self::default()
        };
        let size = ecad_nets::paper(&sheet.title.paper);
        let mut parts: Vec<Rect> = Vec::new();
        for &n in again {
            let body = body_rooms(page, &sheet.symbols[n])
                .into_iter()
                .fold(Rect::EMPTY, Rect::union);
            let Some(cell) = own.near(size, middle(body)) else {
                continue;
            };
            let known = own.rooms.iter().position(|room| room.has(cell));
            let section = known.unwrap_or_else(|| {
                own.rooms.push(own.flood(size, cell));
                own.seeds.push(cell);
                parts.push(Rect::EMPTY);
                parts.len() - 1
            });
            parts[section] = parts[section].union(body);
            own.of.insert(sheet.symbols[n].uuid.clone(), section);
        }
        own.sort_titles(sheet, &parts);
        own
    }

    /// All of the paper in one, for a sheet whose titles all belong to blocks that are drawn again.
    pub fn open(page: &Page, again: &BTreeSet<usize>) -> Self {
        let sheet = page.sheet();
        let mut own = Self {
            captions: captions(page),
            ..Self::default()
        };
        let size = ecad_nets::paper(&sheet.title.paper);
        let start = frame(size).0.min;
        own.rooms.push(own.flood(size, start));
        own.seeds.push(start);
        own.tops.push(i32::MIN);
        own.of = again.iter().map(|&n| (sheet.symbols[n].uuid.clone(), 0)).collect();
        own.titles = (0..sheet.texts.len()).filter(|&n| own.is_title(sheet, n)).collect();
        own
    }

    /// The only title of a section that stands above all of its parts is its own. Others belong to groups in it.
    fn sort_titles(&mut self, sheet: &Sheet, parts: &[Rect]) {
        let titles = sheet.texts.iter().enumerate().filter(|(n, _)| self.is_title(sheet, *n));
        let titles: Vec<(usize, Rect)> = titles
            .map(|(n, t)| (n, extent(&t.text, t.at, t.angle, &t.style)))
            .collect();
        for (room, parts) in std::iter::zip(&self.rooms, parts) {
            let here: Vec<&(usize, Rect)> = titles
                .iter()
                .filter(|title| room.has(Cell::near(middle(title.1))))
                .collect();
            match here[..] {
                [(_, title)] if title.max.y <= parts.min.y => self.tops.push(Area::under(*title).max.y + 1),
                _ => {
                    self.titles.extend(here.iter().map(|title| title.0));
                    self.tops.push(i32::MIN);
                }
            }
        }
    }

    /// Whether a text of the sheet stands above parts to name them.
    pub fn is_title(&self, sheet: &Sheet, text: usize) -> bool {
        looks_like_title(&sheet.texts[text]) && !self.captions.contains(&text)
    }

    pub fn titles(&self) -> &[usize] {
        &self.titles
    }

    /// Whether a place is in the section of a part.
    pub fn is_with(&self, uuid: &str, at: Point) -> bool {
        self.rooms
            .get(self.section(uuid))
            .is_some_and(|room| room.has(Cell::near(at)))
    }

    /// Whether all of an area is in a section.
    pub fn holds(&self, section: usize, area: Area) -> bool {
        let room = self.rooms.get(section);
        room.is_some_and(|room| area.cells().all(|cell| room.has(cell)))
    }

    /// How many sections there are.
    pub fn count(&self) -> usize {
        self.seeds.len()
    }

    /// The section of a part, by its uuid.
    pub fn section(&self, uuid: &str) -> usize {
        self.of.get(uuid).copied().unwrap_or(0)
    }

    /// The room of a section on paper of this size.
    pub fn region(&self, section: usize, size: (Nm, Nm)) -> Region {
        self.flood(size, self.seeds[section]).region(self.tops[section])
    }

    /// The crossing nearest to a place that no line covers.
    fn near(&self, size: (Nm, Nm), to: Point) -> Option<Cell> {
        let (inside, _) = frame(size);
        let to = Cell::near(to);
        let to = Cell::new(
            to.x.clamp(inside.min.x, inside.max.x),
            to.y.clamp(inside.min.y, inside.max.y),
        );
        let around = Area { min: to, max: to }.grown(NEAR);
        let is_free = |cell: &Cell| {
            let there = Area { min: *cell, max: *cell };
            inside.holds(&there) && !self.walls.iter().any(|wall| wall.meets(&there))
        };
        around.cells().filter(is_free).min_by_key(|cell| cell.steps_to(to))
    }

    /// Everything that can be reached from a crossing without passing a line.
    fn flood(&self, size: (Nm, Nm), from: Cell) -> Inside {
        let (area, _) = frame(size);
        let mut inside = Inside {
            area,
            cells: vec![State::Free; (area.size().x * area.size().y) as usize],
        };
        for wall in &self.walls {
            let there = Area {
                min: Cell::new(wall.min.x.max(area.min.x), wall.min.y.max(area.min.y)),
                max: Cell::new(wall.max.x.min(area.max.x), wall.max.y.min(area.max.y)),
            };
            there.cells().for_each(|cell| inside.set(cell, State::Wall));
        }
        let mut open = vec![from];
        inside.set(from, State::Reached);
        while let Some(cell) = open.pop() {
            for by in [Cell::new(1, 0), Cell::new(-1, 0), Cell::new(0, 1), Cell::new(0, -1)] {
                if inside.get(cell + by) == Some(State::Free) {
                    inside.set(cell + by, State::Reached);
                    open.push(cell + by);
                }
            }
        }
        inside
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Free,
    Wall,
    Reached,
}

/// Which crossings of the paper are in a section.
#[derive(Clone, Debug)]
struct Inside {
    area: Area,
    cells: Vec<State>,
}

impl Inside {
    fn place(&self, cell: Cell) -> Option<usize> {
        let there = Area { min: cell, max: cell };
        let at = cell - self.area.min;
        self.area
            .holds(&there)
            .then(|| (at.y * self.area.size().x + at.x) as usize)
    }

    fn get(&self, cell: Cell) -> Option<State> {
        self.place(cell).map(|place| self.cells[place])
    }

    fn set(&mut self, cell: Cell, state: State) {
        if let Some(place) = self.place(cell) {
            self.cells[place] = state;
        }
    }

    fn has(&self, cell: Cell) -> bool {
        self.get(cell) == Some(State::Reached)
    }

    /// The section from a row on, with the rest of the box around it in as few pieces as rows that are alike allow.
    fn region(&self, top: i32) -> Region {
        let inside = Area::around(self.area.cells().filter(|&cell| cell.y >= top && self.has(cell)));
        let mut outside: Vec<Area> = Vec::new();
        let mut open: Vec<Area> = Vec::new();
        for y in inside.min.y..=inside.max.y {
            let runs = self.gaps(&inside, y);
            let (same, ended): (Vec<Area>, Vec<Area>) = open
                .into_iter()
                .partition(|area| runs.contains(&(area.min.x, area.max.x)));
            outside.extend(ended);
            let grown = |(from, to): (i32, i32)| Area {
                min: Cell::new(
                    from,
                    same.iter().find(|area| area.min.x == from).map_or(y, |area| area.min.y),
                ),
                max: Cell::new(to, y),
            };
            open = runs.into_iter().map(grown).collect();
        }
        outside.extend(open);
        Region { inside, outside }
    }

    /// The runs of a row that aren't in the section.
    fn gaps(&self, within: &Area, y: i32) -> Vec<(i32, i32)> {
        let mut runs: Vec<(i32, i32)> = Vec::new();
        for x in (within.min.x..=within.max.x).filter(|&x| !self.has(Cell::new(x, y))) {
            match runs.last_mut() {
                Some(run) if run.1 == x - 1 => run.1 = x,
                _ => runs.push((x, x)),
            }
        }
        runs
    }
}

pub(crate) fn middle(r: Rect) -> Point {
    if r.is_empty() {
        return Point::ZERO;
    }
    Point::new(r.min.x.midpoint(r.max.x), r.min.y.midpoint(r.max.y))
}

fn looks_like_title(text: &SchText) -> bool {
    text.visible && text.boxed.is_none() && (text.style.bold || text.style.size.1 > SIZE * 5 / 4)
}

/// Texts set like titles that stand right below a part, with whatever they could be the title of much further away.
/// How far that is, is our own choice.
fn captions(page: &Page) -> Vec<usize> {
    let sheet = page.sheet();
    let looks = sheet
        .texts
        .iter()
        .enumerate()
        .filter(|(_, text)| looks_like_title(text));
    let titles: Vec<(usize, Area)> = looks
        .map(|(n, t)| (n, Area::under(extent(&t.text, t.at, t.angle, &t.style))))
        .collect();
    if titles.is_empty() {
        return Vec::new();
    }
    let rooms = sheet.symbols.iter().flat_map(|symbol| body_rooms(page, symbol));
    let bodies: Vec<Area> = rooms.map(Area::under).collect();
    let is_caption = |text: &Area| {
        let is_over = |body: &&Area| body.max.y <= text.min.y;
        let (over, others): (Vec<&Area>, Vec<&Area>) = bodies.iter().partition(is_over);
        let right_over = over
            .into_iter()
            .filter(|body| body.min.x <= text.max.x && body.max.x >= text.min.x);
        let nearest = right_over.map(|body| body.gap(text)).min();
        nearest.is_some_and(|gap| gap <= CAPTION && others.iter().all(|body| body.gap(text) > 2 * gap))
    };
    let all = titles.into_iter().filter(|(_, room)| is_caption(room));
    all.map(|(n, _)| n).collect()
}

/// The lines of all shapes and boxes on a sheet, with a little room to both sides, which also closes the gaps that
/// people leave at corners.
fn walls(sheet: &Sheet) -> Vec<Area> {
    let mut all: Vec<Rect> = Vec::new();
    let sides = |a: Point, b: Point| {
        let (c, d) = (Point::new(a.x, b.y), Point::new(b.x, a.y));
        [(a, c), (c, b), (b, d), (d, a)].map(|(from, to)| Rect::around([from, to]))
    };
    for (n, shape) in sheet.shapes.iter().enumerate() {
        match &shape.kind {
            ShapeKind::Rect { a, b, .. } => all.extend(sides(*a, *b)),
            ShapeKind::Polygon(rings) => {
                let is_area = sheet.rule_areas.contains(&(n as u32));
                let ends = rings.iter().filter_map(|ring| Some([*ring.last()?, *ring.first()?]));
                let lines = rings.iter().flat_map(|ring| ring.windows(2));
                all.extend(lines.map(|two| Rect::around(two.iter().copied())));
                all.extend(ends.filter(|_| is_area).map(Rect::around));
            }
            ShapeKind::Circle { centre, radius } => all.push(Rect::around([*centre]).grown(*radius)),
            other => {
                let mut around = Rect::EMPTY;
                other.clone().each_point(|p| around.add(*p));
                all.push(around);
            }
        }
    }
    let boxes = sheet.texts.iter().filter_map(|text| Some((text.at, text.boxed?)));
    all.extend(boxes.flat_map(|(at, (w, h))| sides(at, at + Point::new(w, h))));
    let on_grid = |r: Rect| {
        let last = |v: Nm| (v.div_euclid(STEP) + i64::from(v.rem_euclid(STEP) != 0)) as i32;
        let min = Cell::new(r.min.x.div_euclid(STEP) as i32, r.min.y.div_euclid(STEP) as i32);
        Area {
            min,
            max: Cell::new(last(r.max.x), last(r.max.y)),
        }
        .grown(1)
    };
    all.into_iter().filter(|r| !r.is_empty()).map(on_grid).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(from: Point, to: Point) -> SchShape {
        SchShape {
            kind: ShapeKind::Polygon(vec![vec![from, to]]),
            width: 0,
            style: LineStyle::Solid,
            fill: SchFill::None,
            colour: None,
            src: None,
        }
    }

    #[test]
    fn a_line_across_the_paper_divides_it() {
        let size = (mm(297.0), mm(210.0));
        let sheet = Sheet {
            // It ends 1 mm short of the frame.
            shapes: vec![line(Point::mm(100.0, 13.0), Point::mm(100.0, 210.0))].into(),
            ..Sheet::default()
        };
        let sections = Sections {
            walls: walls(&sheet),
            seeds: vec![Cell::near(Point::mm(50.0, 50.0)), Cell::near(Point::mm(200.0, 50.0))],
            tops: vec![i32::MIN; 2],
            ..Sections::default()
        };
        let line = Cell::near(Point::mm(100.0, 0.0)).x;
        let [left, right] = [0, 1].map(|n| sections.region(n, size));
        assert!(left.inside.max.x < line && line < right.inside.min.x);
        assert!(left.outside.is_empty() && right.outside.is_empty());
    }

    #[test]
    fn a_frame_is_a_section_and_a_hole_in_the_one_around_it() {
        let size = (mm(297.0), mm(210.0));
        let (a, b) = (Point::mm(100.0, 50.0), Point::mm(150.0, 90.0));
        let mut shape = line(a, b);
        shape.kind = ShapeKind::Rect { a, b, radius: 0 };
        let sheet = Sheet {
            shapes: vec![shape].into(),
            ..Sheet::default()
        };
        let sections = Sections {
            walls: walls(&sheet),
            seeds: vec![Cell::near(Point::mm(120.0, 60.0)), Cell::near(Point::mm(20.0, 20.0))],
            tops: vec![i32::MIN; 2],
            ..Sections::default()
        };
        let [frame, around] = [0, 1].map(|n| sections.region(n, size));
        assert!(frame.outside.is_empty() && frame.inside.size().x < (mm(50.0) / STEP) as i32);
        let [hole] = &around.outside[..] else {
            panic!("{:?}", around.outside)
        };
        assert!(hole.holds(&frame.inside));
    }
}
