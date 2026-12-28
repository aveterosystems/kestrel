//! Something to place: a name or a caption, what it looks like in each way it can be drawn, and the spots it can have.

use ecad_model::{Footprint, LayerId, Nm, Point, Rect, Side, Text};
use ecad_rules::shape::{Core, Outline, Part};
use ecad_rules::{Item, ItemId, Rules};

/// What is placed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum What {
    /// The name of a part.
    Name,
    /// By its place in the list of captions.
    Caption(usize),
}

pub(super) struct Label<'a> {
    pub what: What,
    /// The part that it is about, if it isn't about the whole board.
    pub part: Option<u32>,
    /// The part whose text it is, as names are.
    pub footprint: Option<&'a Footprint>,
    pub id: ItemId,
    /// As it is first.
    pub looks: Vec<Look>,
    pub spots: Vec<Spot>,
    /// The spot where it is on the board now.
    pub now: usize,
}

/// It turned and drawn in one way, with its texts where they are now. Without texts it isn't on the board.
pub(super) struct Look {
    pub layer: LayerId,
    pub side: Side,
    pub angle: f64,
    pub letters: Option<(Nm, Nm)>,
    /// More than one keep their places to each other, as those along a connector do.
    pub texts: Vec<Text>,
    /// The place of its first text on the board.
    pub at: Point,
    pub outline: Outline,
    /// The box round each text.
    pub boxes: Vec<Rect>,
    /// Whether it says itself what it is about, so that it can be anywhere.
    pub is_titled: bool,
}

/// A place it can have.
#[derive(Clone, Debug)]
pub(super) struct Spot {
    pub look: usize,
    /// How far the look is moved.
    pub by: Point,
    pub bounds: Rect,
    /// How many findings there are about it whatever the others do.
    pub findings: usize,
    /// Whether it lies under another part, or is a caption that would be taken for that of another part.
    pub is_covered: bool,
    /// What it costs, where a finding costs 1.
    pub cost: f64,
}

impl Label<'_> {
    /// Its first text at a spot, which stands for all of them when rules are asked.
    pub fn text(&self, spot: &Spot) -> Option<Text> {
        self.texts(spot).into_iter().next()
    }

    pub fn texts(&self, spot: &Spot) -> Vec<Text> {
        let look = &self.looks[spot.look];
        let turned = self.footprint.map_or(spot.by, |f| spot.by.rotated(-f.place.angle));
        let texts = look.texts.iter().cloned();
        texts
            .map(|mut text| {
                text.at = text.at + turned;
                text
            })
            .collect()
    }

    pub fn outline(&self, spot: &Spot) -> Outline {
        moved(&self.looks[spot.look].outline, spot.by)
    }

    pub fn is_name(&self) -> bool {
        self.what == What::Name
    }

    /// Whether it has no place on the board at this spot.
    pub fn is_left_out(&self, spot: usize) -> bool {
        self.looks[self.spots[spot].look].texts.is_empty()
    }
}

impl Look {
    pub fn of(
        rules: &Rules,
        footprint: Option<&Footprint>,
        texts: Vec<Text>,
        letters: Option<(Nm, Nm)>,
    ) -> Option<Self> {
        let first = texts.first()?;
        let (layer, angle) = (first.layer, first.angle);
        let at = footprint.map_or(first.at, |f| f.place.apply(first.at));
        let outline = |text: &Text| rules.outline(Item::Text(text, footprint), text.layer);
        let outlines: Vec<Outline> = texts.iter().map(outline).collect();
        Some(Self {
            layer,
            side: rules.board().layers.get(layer.0 as usize)?.side,
            angle,
            letters,
            at,
            boxes: outlines.iter().map(|outline| outline.bounds).collect(),
            outline: Outline::new(outlines.into_iter().flat_map(|outline| outline.parts).collect()),
            texts,
            is_titled: false,
        })
    }

    /// Nothing on the board.
    pub fn none(layer: LayerId) -> Self {
        Self {
            layer,
            side: Side::Top,
            angle: 0.0,
            letters: None,
            texts: Vec::new(),
            at: Point::ZERO,
            outline: Outline::new(Vec::new()),
            boxes: Vec::new(),
            is_titled: false,
        }
    }
}

impl Spot {
    /// Without a place on the board.
    pub fn none(look: usize, cost: f64) -> Self {
        Self {
            look,
            by: Point::ZERO,
            bounds: Rect::EMPTY,
            findings: 0,
            is_covered: false,
            cost,
        }
    }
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

pub(super) fn shifted(r: &Rect, by: Point) -> Rect {
    if r.is_empty() {
        return *r;
    }
    Rect {
        min: r.min + by,
        max: r.max + by,
    }
}
