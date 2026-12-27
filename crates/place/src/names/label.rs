//! A name to place: what it looks like turned and with smaller letters, and the spots it can have.

use ecad_edit::{Command, Item as Edited, NamePlace, name_of_part};
use ecad_model::{Board, Footprint, LayerId, Nm, Point, Text};
use ecad_rules::shape::{Core, Outline, Part};
use ecad_rules::{Constraint, Item, ItemId, Rules};

/// The least height of letters where the board sets no limit, which is what KiCad starts a board with.
const USUAL_LEAST: Nm = 800_000;
/// Heights are multiples of this, as somebody will read them.
const STEP: Nm = 10_000;

pub(super) struct Label<'a> {
    pub part: u32,
    pub footprint: &'a Footprint,
    pub id: ItemId,
    pub layer: LayerId,
    /// As it is first.
    pub looks: Vec<Look>,
    /// Where it is first.
    pub spots: Vec<Spot>,
}

/// A name turned and drawn in one way, with its text where it is now.
pub(super) struct Look {
    pub angle: f64,
    pub letters: Option<(Nm, Nm)>,
    pub text: Text,
    /// The place of its text on the board.
    pub at: Point,
    pub outline: Outline,
}

/// A place a name can have.
#[derive(Clone, Debug)]
pub(super) struct Spot {
    pub look: usize,
    /// How far the look is moved.
    pub by: Point,
    pub bounds: ecad_model::Rect,
    /// How many findings there are about it whatever the other names do.
    pub findings: usize,
    /// Whether it lies under another part.
    pub is_covered: bool,
    /// What it costs, where a finding costs 1.
    pub cost: f64,
}

impl Label<'_> {
    pub fn text(&self, spot: &Spot) -> Text {
        self.looks[spot.look].moved_text(self.footprint, spot.by)
    }

    pub fn outline(&self, spot: &Spot) -> Outline {
        moved(&self.looks[spot.look].outline, spot.by)
    }

    pub fn place(&self, spot: &Spot) -> NamePlace {
        let look = &self.looks[spot.look];
        NamePlace {
            part: self.part,
            at: look.at + spot.by,
            angle: look.angle,
            letters: look.letters,
        }
    }
}

impl Look {
    fn of(rules: &Rules, footprint: &Footprint, text: &Text, letters: Option<(Nm, Nm)>) -> Self {
        Self {
            angle: text.angle,
            letters,
            at: footprint.place.apply(text.at),
            outline: rules.outline(Item::Text(text, Some(footprint)), text.layer),
            text: text.clone(),
        }
    }

    /// The text in the part's own coordinates, once it is moved on the board.
    pub fn moved_text(&self, footprint: &Footprint, by: Point) -> Text {
        let mut text = self.text.clone();
        text.at = (self.at + by - footprint.place.at).rotated(-footprint.place.angle);
        text
    }
}

/// The names of some parts as they are and as they are read from the two directions. Parts whose name draws nothing are
/// left out.
pub(super) fn labels<'a>(rules: &'a Rules, parts: &[u32]) -> Vec<Label<'a>> {
    let board = rules.board();
    let turned = [0.0, 90.0].map(|angle| {
        let places = parts.iter().filter_map(|&part| place(board, part, angle, None));
        drawn(board, places.collect())
    });
    let label = |&part: &u32| {
        let Edited::Property(_, property) = name_of_part(board, part)? else {
            return None;
        };
        let footprint = &*board.footprints[part as usize];
        let text = name(board, part)?;
        let mut looks = vec![Look::of(rules, footprint, text, None)];
        for board in turned.iter().flatten() {
            looks.push(Look::of(rules, footprint, name(board, part)?, None));
        }
        (!looks[0].outline.is_empty()).then(|| Label {
            part,
            footprint,
            id: ItemId::PropertyText(part, property),
            layer: text.layer,
            looks,
            spots: Vec::new(),
        })
    };
    parts.iter().filter_map(label).collect()
}

/// Adds how the name looks with smaller letters, down to the least that the board allows. Gives which looks are new.
pub(super) fn add_smaller(rules: &Rules, label: &mut Label) -> std::ops::Range<usize> {
    let board = rules.board();
    let first = label.looks.len();
    for letters in smaller(rules, label) {
        for angle in [0.0, 90.0] {
            let place = place(board, label.part, angle, Some(letters));
            let drawn = drawn(board, place.into_iter().collect());
            if let Some(text) = drawn.as_ref().and_then(|board| name(board, label.part)) {
                let look = Look::of(rules, label.footprint, text, Some(letters));
                label.looks.push(look);
            }
        }
    }
    first..label.looks.len()
}

/// Whether the letters of a name are as large as the board asks for, as they are now.
pub(super) fn is_large_enough(rules: &Rules, label: &Label) -> bool {
    let style = &label.looks[0].text.style;
    let is_at_least = |v: Nm, constraint| v >= least(rules, label, constraint);
    is_at_least(style.size.1, Constraint::TextHeight) && is_at_least(ecad_text::pen(style), Constraint::TextThickness)
}

fn least(rules: &Rules, label: &Label, constraint: Constraint) -> Nm {
    let item = Item::Text(&label.looks[0].text, Some(label.footprint));
    rules.ask(constraint, item, None, Some(label.layer)).min.unwrap_or(0)
}

/// The heights and strokes of letters between what the name has and the least the board allows, the larger first.
fn smaller(rules: &Rules, label: &Label) -> Vec<(Nm, Nm)> {
    let style = &label.looks[0].text.style;
    let (width, height) = style.size;
    let pen = ecad_text::pen(style);
    let least_pen = least(rules, label, Constraint::TextThickness);
    let least_height = match least(rules, label, Constraint::TextHeight) {
        0 => USUAL_LEAST,
        least => least,
    };
    // Strokes are never wider than a quarter of the narrower side of a letter, so letters can be too small for them.
    let for_pen = 4 * least_pen * height / width.min(height).max(1);
    let least_height = least_height.max(for_pen);
    if height <= least_height {
        return Vec::new();
    }
    let between = ((height + least_height) / 2 / STEP * STEP).max(least_height);
    let mut heights = vec![between, least_height];
    heights.dedup();
    let letters = |new: Nm| (new, (pen * new / height).max(least_pen));
    heights.into_iter().map(letters).collect()
}

fn place(board: &Board, part: u32, angle: f64, letters: Option<(Nm, Nm)>) -> Option<NamePlace> {
    let at = board.footprints[part as usize].place.apply(name(board, part)?.at);
    Some(NamePlace {
        part,
        at,
        angle,
        letters,
    })
}

/// The board with names put as the command would put them, so that what is weighed is what comes out.
fn drawn(board: &Board, places: Vec<NamePlace>) -> Option<Board> {
    Command::PlaceNames(places).on(board).ok().map(|outcome| outcome.board)
}

pub(super) fn name(board: &Board, part: u32) -> Option<&Text> {
    let Edited::Property(f, property) = name_of_part(board, part)? else {
        return None;
    };
    board.footprints[f as usize].properties[property as usize].text.as_ref()
}

/// An outline further on.
fn moved(outline: &Outline, by: Point) -> Outline {
    let part = |part: &Part| {
        let core = match &part.core {
            Core::Point(p) => Core::Point(*p + by),
            Core::Line(a, b) => Core::Line(*a + by, *b + by),
            // The strokes of letters are lines. Letters of an outline font are areas.
            Core::Arc(arc, _) => return Part::arc(arc_moved(arc, by), part.radius),
            Core::Area(area) => {
                let rings = area.rings().iter();
                let rings = rings.map(|ring| ring.iter().map(|&p| p + by).collect());
                return Part::area(rings.collect(), part.radius);
            }
        };
        Part::new(core, part.radius)
    };
    Outline::new(outline.parts.iter().map(part).collect())
}

fn arc_moved(arc: &ecad_model::Arc3, by: Point) -> ecad_model::Arc3 {
    ecad_model::Arc3 {
        start: arc.start + by,
        mid: arc.mid + by,
        end: arc.end + by,
    }
}
