//! A caption, which is a text that says what a part, its pins or the board are for: the ways it can be drawn, and where
//! each way can stand.

use std::sync::Arc;

use ecad_model::{Board, HAlign, LayerId, Nm, Point, Rect, Side, Text, TextStyle, VAlign};
use ecad_rules::{Constraint, ItemId, Rules};

use super::body::Body;
use super::label::{Label, Look, Spot, What};
use super::name::{least, smaller};
use super::row;
use super::spots::{Choice, at_pad, beside, over, way};

/// Strokes are this share of the height of their letters, as in KiCad's convention: 0.15 mm for 1 mm.
const PEN: f64 = 0.15;
/// What it costs to say it in smaller letters, for each step.
const SMALLER: f64 = 0.15;
/// What it costs that the texts of pins don't stand in one line.
const OUT_OF_LINE: f64 = 0.2;
/// What it costs to list the pins in one text beside their part, as one has to count the pins then.
const LISTED: f64 = 0.35;
/// What it costs to have that list elsewhere on the board, and for each millimetre between the middles.
const ELSEWHERE: f64 = 0.15;
const AWAY: f64 = 0.03;
/// What it costs to be on the other side of the board than the part.
const FAR_SIDE: f64 = 1.2;
/// What it costs that something isn't said at all.
const MISSING: f64 = 8.0;

/// A caption that wants a place.
#[derive(Clone, Debug, PartialEq)]
pub struct Caption {
    /// The part it is about, or none for the board as a whole.
    pub part: Option<u32>,
    pub says: Says,
    /// How tall its letters are, if there is room for that.
    pub height: Nm,
    /// The silkscreens it can be on, the best first.
    pub layers: Vec<LayerId>,
    /// Its texts as they are on the board now, if they are.
    pub now: Vec<Text>,
}

/// What a caption says, and where that belongs.
#[derive(Clone, Debug, PartialEq)]
pub enum Says {
    /// Beside the part, or anywhere when it is about the board.
    Words(Arc<str>),
    /// Each beside a pad of the part, by its place in the list of pads. They keep in line.
    Pins {
        each: Vec<(u32, Arc<str>)>,
        /// All of it in one text, for where there is no room at the pins. Empty for a row that is only worth it where it
        /// is neat, and else left out.
        listed: Arc<str>,
        /// The same with the name of the part, for where there is no room beside that either.
        titled: Arc<str>,
    },
    /// Next to one pad, by its place in the list of pads.
    Mark(u32, Arc<str>),
}

/// A way to draw a caption, and how far it can be moved from there at what cost.
pub(super) type Way = (Look, Vec<(Point, f64)>);

/// The captions, none of them on the board yet.
pub(super) fn labels<'a>(captions: &[Caption]) -> Vec<Label<'a>> {
    let label = |(n, caption): (usize, &Caption)| {
        let layer = *caption.layers.first()?;
        Some(Label {
            what: What::Caption(n),
            part: caption.part,
            footprint: None,
            // No text of the board has these numbers.
            id: ItemId::Text(u32::MAX - n as u32),
            looks: vec![Look::none(layer)],
            spots: vec![Spot::none(0, MISSING)],
            now: 0,
        })
    };
    captions.iter().enumerate().filter_map(label).collect()
}

/// The way it is on the board now, and what that costs.
pub(super) fn as_it_is(rules: &Rules, caption: &Caption) -> Option<Way> {
    let first = caption.now.first()?;
    let is_listed = matches!(&caption.says, Says::Pins { each, .. } if each.len() != caption.now.len());
    let mut cost = if is_listed { LISTED } else { 0.0 };
    cost += if first.style.size.1 < caption.height {
        SMALLER
    } else {
        0.0
    };
    cost += if caption.layers.first() != Some(&first.layer) {
        FAR_SIDE
    } else {
        0.0
    };
    let mut look = Look::of(rules, None, caption.now.clone(), None)?;
    look.is_titled = matches!(&caption.says, Says::Pins { titled, .. } if *titled == first.text);
    let is_good = match (&caption.says, caption.part) {
        (Says::Pins { each, .. }, Some(part)) if !is_listed => {
            row::is_in_line(rules.board(), part, each, &caption.now) && row::is_readable(&look)
        }
        _ => true,
    };
    is_good.then(|| (look, vec![(Point::ZERO, cost)]))
}

/// The ways to draw it at full size on its own side, or, `further` on, the lesser ways.
pub(super) fn ways(rules: &Rules, bodies: &[Body], caption: &Caption, further: bool) -> Vec<Way> {
    let mut ways = Vec::new();
    for (n, (layer, style, cost)) in styles(rules, caption).into_iter().enumerate() {
        if (n > 0) == further {
            ways.extend(drawn(rules, bodies, caption, (layer, &style), cost));
        }
        if further
            && let (Says::Pins { listed, titled, .. }, Some(part)) = (&caption.says, caption.part)
            && !listed.is_empty()
        {
            let (look, body) = (
                (
                    layer,
                    &TextStyle {
                        h: HAlign::Left,
                        ..style
                    },
                ),
                &bodies[part as usize],
            );
            ways.extend(round_part(rules, body, look, listed, cost + LISTED));
            let mut anywhere = over_board(rules, look, titled, cost + LISTED);
            anywhere.iter_mut().for_each(|way| near_first(way, body));
            anywhere.iter_mut().for_each(|(look, _)| look.is_titled = true);
            ways.extend(anywhere);
        }
    }
    ways
}

/// Rows of pins where some texts stand further out than others, each with what it costs, as [`row::staggered`] has them.
pub(super) fn staggered(rules: &Rules, bodies: &[Body], caption: &Caption) -> Vec<(Vec<Vec<Text>>, f64)> {
    let (Says::Pins { each, listed, .. }, Some(part)) = (&caption.says, caption.part) else {
        return Vec::new();
    };
    if listed.is_empty() {
        return Vec::new();
    }
    let part = (part, &bodies[part as usize]);
    let looks = styles(rules, caption).into_iter();
    let rows = looks.map(|(layer, style, cost)| (row::staggered(rules, part, (layer, &style), each), cost));
    rows.flat_map(|(rows, cost)| rows.into_iter().map(move |row| (row, cost + OUT_OF_LINE)))
        .collect()
}

/// Each silkscreen it can be on with letters of each size, and what those cost. The first is the best.
fn styles(rules: &Rules, caption: &Caption) -> Vec<(LayerId, TextStyle, f64)> {
    let on = |(n, &layer): (usize, &LayerId)| {
        let full = style(rules, layer, caption.height);
        let far = FAR_SIDE * n as f64;
        let sizes = smaller(rules, &text(Arc::default(), layer, Point::ZERO, 0.0, &full), None);
        let lesser = sizes
            .into_iter()
            .map(|letters| sized(&full, letters))
            .collect::<Vec<_>>();
        let all = std::iter::once(full).chain(lesser).enumerate();
        all.map(|(step, style)| (layer, style, far + SMALLER * step as f64))
            .collect::<Vec<_>>()
    };
    caption.layers.iter().enumerate().flat_map(on).collect()
}

fn drawn(rules: &Rules, bodies: &[Body], caption: &Caption, look: (LayerId, &TextStyle), cost: f64) -> Vec<Way> {
    let Some(part) = caption.part else {
        let Says::Words(words) = &caption.says else {
            return Vec::new();
        };
        return over_board(rules, look, words, cost);
    };
    let body = &bodies[part as usize];
    match &caption.says {
        Says::Words(words) => round_part(rules, body, look, words, cost),
        Says::Pins { each, .. } => row::ways(rules, (part, body), look, each, cost),
        Says::Mark(pad, words) => {
            let footprint = &rules.board().footprints[part as usize];
            let Some(pad) = footprint.pads.get(*pad as usize) else {
                return Vec::new();
            };
            let pad = footprint.place.apply(pad.at);
            let room = body.on(rules.board(), look.0);
            let choices = |size, _| at_pad(&room, pad, size);
            turned(rules, look, words, &[0.0], cost, choices)
        }
    }
}

fn round_part(rules: &Rules, body: &Body, look: (LayerId, &TextStyle), words: &Arc<str>, cost: f64) -> Vec<Way> {
    let room = body.on(rules.board(), look.0);
    turned(rules, look, words, &[0.0, 90.0], cost, |size, is_turned| {
        beside(&room, size, is_turned, true)
    })
}

fn over_board(rules: &Rules, look: (LayerId, &TextStyle), words: &Arc<str>, cost: f64) -> Vec<Way> {
    let Some(board) = edge(rules.board()) else {
        return Vec::new();
    };
    turned(rules, look, words, &[0.0], cost, |size, _| over(&board, size))
}

/// Makes places cost more the further they are from a part, not from a corner of the board.
fn near_first((look, places): &mut Way, body: &Body) {
    let middle = |r: &Rect| Point::new((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2);
    let (letters, part) = (middle(&look.outline.bounds), middle(&body.outline.bounds));
    let least = places.iter().map(|(_, cost)| *cost).fold(f64::INFINITY, f64::min);
    let distance = |by: Point| (letters + by).distance(part) / 1e6;
    places
        .iter_mut()
        .for_each(|(by, cost)| *cost = least + ELSEWHERE + AWAY * distance(*by));
}

/// One text at each of some angles.
fn turned(
    rules: &Rules,
    (layer, style): (LayerId, &TextStyle),
    words: &Arc<str>,
    angles: &[f64],
    cost: f64,
    choices: impl Fn(Point, bool) -> Vec<Choice>,
) -> Vec<Way> {
    let way = |&angle: &f64| {
        let text = text(words.clone(), layer, Point::ZERO, angle, style);
        let look = Look::of(rules, None, vec![text], None)?;
        let letters = look.outline.bounds;
        (!letters.is_empty()).then(|| {
            let choices = choices(letters.max - letters.min, angle != 0.0);
            let places = choices.into_iter();
            let places = places.map(|choice| (way(Point::ZERO, &letters, choice.middle), cost + choice.cost));
            (look, places.collect())
        })
    };
    angles.iter().filter_map(way).collect()
}

/// Letters of a height, or of the least that the board allows.
fn style(rules: &Rules, layer: LayerId, height: Nm) -> TextStyle {
    let is_far = rules.board().layers.get(layer.0 as usize).map(|layer| layer.side) == Some(Side::Bottom);
    let style = |height: Nm, pen: Nm| TextStyle {
        size: (height, height),
        thickness: Some(pen),
        bold: false,
        italic: false,
        mirrored: is_far,
        h: HAlign::Centre,
        v: VAlign::Middle,
        face: None,
    };
    let pen = |height: Nm| (height as f64 * PEN).round() as Nm;
    let asked = text(Arc::default(), layer, Point::ZERO, 0.0, &style(height, pen(height)));
    let height = height.max(least(rules, &asked, None, Constraint::TextHeight));
    style(
        height,
        pen(height).max(least(rules, &asked, None, Constraint::TextThickness)),
    )
}

fn sized(style: &TextStyle, (height, pen): (Nm, Nm)) -> TextStyle {
    TextStyle {
        size: (height, height),
        thickness: Some(pen),
        ..style.clone()
    }
}

pub(super) fn text(words: Arc<str>, layer: LayerId, at: Point, angle: f64, style: &TextStyle) -> Text {
    Text {
        text: words,
        at,
        angle,
        style: style.clone(),
        room: None,
        layer,
        knockout: false,
        outlines: None,
        visible: true,
        src: None,
    }
}

/// The box round the edge of the board.
fn edge(board: &Board) -> Option<Rect> {
    let is_edge = |layer: LayerId| {
        let layer = board.layers.get(layer.0 as usize);
        layer.is_some_and(|layer| layer.kind == ecad_model::LayerKind::Edge)
    };
    let lines = board.shapes.iter().filter(|shape| is_edge(shape.layer));
    let parts = lines.flat_map(|shape| ecad_rules::shape::drawing(shape, &Default::default()));
    let all = parts.fold(Rect::EMPTY, |all, part| all.union(part.bounds()));
    (!all.is_empty()).then_some(all)
}
