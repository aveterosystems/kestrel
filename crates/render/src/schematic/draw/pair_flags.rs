//! What the rules ask of differential pairs, beside their wires: a ring round both, and a line to a box with the class,
//! the width and the gap.

use ecad_model::*;
use ecad_nets::Page;

use super::words::plain;
use crate::{
    geometry::{Solid, corners},
    schematic::{
        PairRule,
        painter::{LINE, Level, MIL, PEN, Painter, Shade},
    },
};

/// Half the width of the ring, and how far it reaches past the wires.
const RING: Nm = 900_000;
const PAST: Nm = 200_000;
/// How high the letters of both lines are, how high the box is, and the room at its ends.
const TITLE: Nm = 1_100_000;
const FIGURES: Nm = 950_000;
const HIGH: Nm = 4_400_000;
const MARGIN: Nm = 800_000;
/// How far in the line meets the box.
const IN: Nm = 2_000_000;
/// What stays free round a box, and the steps in which a place for it is looked for.
const FREE: Nm = 700_000;
const STEP: Nm = 100 * MIL;
const STEPS: Nm = 9;
/// The shortest way that two wires go side by side, and the furthest they can be apart.
const LEAST: Nm = 100 * MIL;
const APART: Nm = 400 * MIL;

/// Every pair whose wires go side by side for a bit and have room for a box near them. Gives the area of the boxes.
pub fn pair_flags(p: &mut Painter, page: &Page) -> Rect {
    let pairs = std::mem::take(&mut p.signs.pairs);
    let mut taken: Vec<Rect> = vec![];
    for (rule, wires) in &pairs {
        let figures = figures(rule, p.signs.in_mils);
        let title = format!("{}, pair", rule.class);
        let wide = [(&title, TITLE), (&figures, FIGURES)].map(|(words, size)| {
            let area = p.area_of(words, Point::ZERO, 0.0, &style(size));
            area.map_or(0, |area| area.bounds().max.x)
        });
        let wide = wide[0].max(wide[1]) + 2 * MARGIN;
        let ways = side_by_side(page.sheet(), wires);
        let room = Room { page, taken: &taken, p };
        if let Some(flag) = ways.iter().find_map(|way| room.place(way, wide)) {
            taken.push(flag.area);
            flag.draw(p, &title, &figures);
        }
    }
    p.signs.pairs = pairs;
    taken.into_iter().fold(Rect::EMPTY, Rect::union)
}

fn style(size: Nm) -> TextStyle {
    TextStyle {
        bold: size == TITLE,
        thickness: Some(if size == TITLE { size / 5 } else { PEN }),
        ..plain(size, HAlign::Left, VAlign::Middle)
    }
}

/// The width and the gap in words, as far as they are given.
fn figures(rule: &PairRule, in_mils: bool) -> String {
    let (one, digits, unit) = if in_mils { (MIL, 1, "mil") } else { (MM, 3, "mm") };
    let show = |length: Nm| {
        let words = format!("{:.digits$}", length as f64 / one as f64);
        words.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    match (rule.width.map(show), rule.gap.map(show)) {
        (Some(width), Some(gap)) => format!("Track {width}, gap {gap} {unit}"),
        (Some(width), None) => format!("Track {width} {unit}"),
        (None, Some(gap)) => format!("Gap {gap} {unit}"),
        (None, None) => String::new(),
    }
}

/// A stretch where a wire of one net goes beside one of the other. Along is x for level wires, and y for upright ones.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Way {
    is_level: bool,
    along: [Nm; 2],
    across: [Nm; 2],
}

/// All those stretches, the longest first.
fn side_by_side(sheet: &Sheet, wires: &[Vec<u32>; 2]) -> Vec<Way> {
    let line = |&i: &u32| sheet.wires.get(i as usize).map(|wire| (wire.start, wire.end));
    let mut ways = vec![];
    for (a, b) in wires[0].iter().filter_map(line) {
        for (c, d) in wires[1].iter().filter_map(line) {
            let level = [a, b, c, d].map(|at| (at.x, at.y));
            let upright = level.map(|(x, y)| (y, x));
            ways.extend(beside(true, level).or_else(|| beside(false, upright)));
        }
    }
    ways.sort_by_key(|way: &Way| way.along[0] - way.along[1]);
    ways
}

/// The stretch along which a line from the first place to the second goes beside one from the third to the last.
fn beside(is_level: bool, [a, b, c, d]: [(Nm, Nm); 4]) -> Option<Way> {
    let along = [a.0.min(b.0).max(c.0.min(d.0)), a.0.max(b.0).min(c.0.max(d.0))];
    let across = [a.1.min(c.1), a.1.max(c.1)];
    let is_straight = a.1 == b.1 && c.1 == d.1;
    let apart = across[1] - across[0];
    (is_straight && along[1] - along[0] >= LEAST && (1..=APART).contains(&apart)).then_some(Way {
        is_level,
        along,
        across,
    })
}

impl Way {
    fn at(&self, along: Nm, across: Nm) -> Point {
        if self.is_level {
            Point::new(along, across)
        } else {
            Point::new(across, along)
        }
    }
}

struct Flag {
    way: Way,
    /// Where along the wires the ring is.
    along: Nm,
    /// Where the line leaves the ring, and where it meets the box.
    line: [Point; 2],
    area: Rect,
}

/// What there is on the sheet already.
struct Room<'a> {
    page: &'a Page<'a>,
    taken: &'a [Rect],
    p: &'a Painter,
}

impl Room<'_> {
    /// The nearest free place for a box this wide, first in the middle of the wires and below or to the right of them.
    fn place(&self, way: &Way, wide: Nm) -> Option<Flag> {
        let [from, to] = way.along;
        let middles = [2, 1, 3].map(|quarter| from + (to - from) * quarter / 4);
        let mut places = (1..=STEPS).flat_map(|step| {
            let sides = [true, false].map(|after| (step * STEP, after));
            sides.into_iter().flat_map(|side| middles.map(|along| (along, side)))
        });
        places.find_map(|(along, (off, after))| {
            let flag = Flag::new(way, along, off, after, wide);
            self.is_free(&flag).then_some(flag)
        })
    }

    fn is_free(&self, flag: &Flag) -> bool {
        let area = flag.area.grown(FREE);
        let line = Rect::around(flag.line).grown(MIL);
        let (w, h) = ecad_nets::paper(&self.page.sheet().title.paper);
        // Inside the frame, and not on the title block.
        let paper = Rect::around([Point::ZERO, Point::new(w, h)]).grown(-12 * MM);
        let title = Rect::around([Point::new(w - 120 * MM, h - 44 * MM), Point::new(w, h)]);
        let is_inside = corners(&area).into_iter().all(|corner| paper.contains(corner));
        let is_wire = |item| matches!(item, ecad_nets::Item::Wire(_));
        let mut things = self.p.hits.iter();
        is_inside
            && !title.intersects(&area)
            && !self.taken.iter().any(|taken| taken.intersects(&area))
            && !things.any(|(item, solid)| solid.touches(&area) || !is_wire(*item) && solid.touches(&line))
    }
}

impl Flag {
    /// `off` is how far the box is from the ring, and `after` whether it is below or to the right of the wires.
    fn new(way: &Way, along: Nm, off: Nm, after: bool, wide: Nm) -> Self {
        let [low, high] = way.across;
        let (from, by) = if after {
            (high + PAST + RING, off)
        } else {
            (low - PAST - RING, -off)
        };
        let line = [way.at(along, from), way.at(along, from + by)];
        let end = line[1];
        let corner = match (way.is_level, after) {
            (true, true) => Point::new(end.x - IN, end.y),
            (true, false) => Point::new(end.x - IN, end.y - HIGH),
            (false, true) => Point::new(end.x, end.y - HIGH / 2),
            (false, false) => Point::new(end.x - wide, end.y - HIGH / 2),
        };
        Self {
            way: *way,
            along,
            line,
            area: Rect::around([corner, corner + Point::new(wide, HIGH)]),
        }
    }

    fn draw(&self, p: &mut Painter, title: &str, figures: &str) {
        let colour = Shade::Bus as u32;
        let r = PEN as f64 / 2.0;
        let place = |along: Nm, across: Nm| self.way.at(self.along + along, across);
        let [low, high] = [self.way.across[0] - PAST, self.way.across[1] + PAST];
        for side in [-RING, RING] {
            p.strokes(LINE, colour, PEN, &[place(side, low), place(side, high)]);
        }
        for (across, by) in [(low, -RING), (high, RING)] {
            let cap = Arc3 {
                start: place(-RING, across),
                mid: place(0, across + by),
                end: place(RING, across),
            };
            p.add(Level::Line, LINE, colour, 0, &Solid::arc(&cap, r));
        }
        p.strokes(LINE, colour, PEN, &self.line);
        let [a, b, c, d] = corners(&self.area);
        p.strokes(LINE, colour, PEN, &[a, b, c, d, a]);
        let from = self.area.min;
        for (words, size, shade, down) in [
            (title, TITLE, Shade::Ink, HIGH * 3 / 10),
            (figures, FIGURES, Shade::Quiet, HIGH * 7 / 10),
        ] {
            p.words(shade as u32, words, from + Point::new(MARGIN, down), 0.0, &style(size));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figures_have_no_empty_digits_and_leave_out_what_is_not_given() {
        let rule = |width, gap| PairRule {
            nets: ["/D+".into(), "/D-".into()],
            class: "USB".into(),
            width,
            gap,
        };
        let both = rule(Some(200_000), Some(127_000));
        assert_eq!(figures(&both, false), "Track 0.2, gap 0.127 mm");
        assert_eq!(figures(&both, true), "Track 7.9, gap 5 mil");
        assert_eq!(figures(&rule(None, Some(MM)), false), "Gap 1 mm");
    }

    #[test]
    fn wires_go_side_by_side_where_they_overlap() {
        let mm = |x: Nm, y: Nm| (x * MM, y * MM);
        let way = beside(true, [mm(0, 5), mm(30, 5), mm(40, 8), mm(10, 8)]).unwrap();
        assert_eq!((way.along, way.across), ([10 * MM, 30 * MM], [5 * MM, 8 * MM]));
        // One after the other, too far apart, and one that isn't level.
        assert_eq!(beside(true, [mm(0, 5), mm(10, 5), mm(10, 8), mm(20, 8)]), None);
        assert_eq!(beside(true, [mm(0, 5), mm(30, 5), mm(0, 50), mm(30, 50)]), None);
        assert_eq!(beside(true, [mm(0, 5), mm(30, 5), mm(0, 8), mm(30, 9)]), None);
    }
}
