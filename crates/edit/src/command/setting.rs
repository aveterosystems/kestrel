//! One property of the selected items.

use std::sync::Arc;

use ecad_model::*;

use super::add::{check_hole, check_layer, check_net, check_shape, check_width, is_copper};
use super::area::{AreaSetting, set_area};
use super::cover::CoverPart;
use super::draft::Draft;
use super::drilling::{set_back_drill, set_test_point};
use super::lettering::{TextSetting, is_read_from_below, set_text};
use super::{Error, check_angle, check_place, dimension};
use crate::item::Item;
use crate::motion::Motion;

/// A property and its new value.
#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    /// Of a part, such as `R12`.
    Reference(Arc<str>),
    /// Of a part, such as `10k`.
    Value(Arc<str>),
    /// Of a part, via or text.
    At(Point),
    /// Of a part, via or text, which keeps its height on the board.
    X(Nm),
    Y(Nm),
    /// Of a part or text, as it is drawn on the board.
    Angle(f64),
    /// Of a part. It is turned over about its own place.
    Side(Side),
    /// Of a track, or of the line of a drawing.
    Width(Nm),
    ViaSize(Nm),
    ViaDrill(Nm),
    /// Of a via: what closes its hole, all of it at once.
    Cover(Cover),
    /// Of a via: one way of closing its hole, with the rest as it is. `None` leaves it to the board.
    CoverPart(CoverPart, Option<bool>),
    /// Of a track, zone, drawing or text.
    Layer(LayerId),
    /// Of a track, via, zone or drawing on copper.
    Net(NetId),
    /// Of a copper area.
    Area(AreaSetting),
    /// Of a text on the board.
    Text(TextSetting),
    /// What the inside of a drawn circle, box or outline holds.
    Fill(Fill),
    /// Of a part, as a mark for whoever builds the board. A locked part takes it too, as nothing moves.
    DoNotFit(bool),
    InPartsList(bool),
    InPositions(bool),
    /// Of a part: whether its pads are test points, as a mark for whoever tests the board.
    TestPoint(bool),
    /// Of a part: its 3D models, and the library and name of the footprint that has them.
    Models(Arc<str>, Vec<Model3d>),
    /// Of a via, or of every plated hole of a part: the back drill from the top (0) or the bottom (1), or none.
    BackDrill(usize, Option<BackDrill>),
    /// Of a via or part: how wide its back drills from one side are, where it has them.
    BackDrillWidth(usize, Nm),
}

impl Setting {
    /// Whether it is a mark on a part, which changes nothing of the board itself.
    pub(super) fn is_mark(&self) -> bool {
        matches!(
            self,
            Self::DoNotFit(_) | Self::InPartsList(_) | Self::InPositions(_) | Self::TestPoint(_) | Self::Models(..)
        )
    }
}

const WHOLE: Error = Error::Unfit("Text boxes, tables and dimensions from KiCad 5 can only be moved here.");

/// Changes every unit that has the setting. Fails when none has it.
pub(super) fn set(draft: &mut Draft, units: &[Vec<Item>], to: &Setting) -> Result<(), Error> {
    check(&draft.board, to)?;
    let mut any = units.is_empty();
    for unit in units {
        any |= match *unit.as_slice() {
            [item] => set_one(draft, item, to)?,
            [item, Item::Shape(mask)] if is_mask(&draft.board, mask) => set_with_mask(draft, item, mask, to)?,
            [item, ..] if dimension::number(&draft.board, item).is_some() => match to {
                Setting::Width(_) | Setting::Layer(_) => unit
                    .iter()
                    .try_fold(false, |any, &item| Ok(any | set_one(draft, item, to)?))?,
                _ => false,
            },
            _ => match to {
                Setting::Width(_) | Setting::Layer(_) | Setting::Net(_) => return Err(WHOLE),
                _ => false,
            },
        };
    }
    if any {
        Ok(())
    } else {
        Err(Error::Unfit("Nothing selected has this property."))
    }
}

fn check(board: &Board, to: &Setting) -> Result<(), Error> {
    match *to {
        Setting::At(p) => check_place(p),
        Setting::X(v) | Setting::Y(v) => check_place(Point::new(v, v)),
        Setting::Angle(angle) => check_angle(angle),
        Setting::Side(Side::Inner) => Err(Error::Unfit("A part must be on the top or bottom.")),
        Setting::Width(width) => check_width(width),
        Setting::Layer(layer) => check_layer(board, layer),
        Setting::Net(net) => check_net(board, net),
        _ => Ok(()),
    }
}

/// Whether the item has the setting at all.
fn set_one(draft: &mut Draft, item: Item, to: &Setting) -> Result<bool, Error> {
    match (to, item) {
        (Setting::Reference(words), Item::Footprint(n)) => return set_property(draft, n, "Reference", words),
        (Setting::Value(words), Item::Footprint(n)) => return set_property(draft, n, "Value", words),
        (Setting::At(_) | Setting::X(_) | Setting::Y(_), _) => {
            let Some(at) = place(&draft.board, item) else {
                return Ok(false);
            };
            let to = match *to {
                Setting::X(x) => Point::new(x, at.y),
                Setting::Y(y) => Point::new(at.x, y),
                Setting::At(to) => to,
                _ => at,
            };
            draft.carry(&[item], Motion::Shift(to - at));
        }
        (Setting::Angle(to), _) => {
            let (Some(at), Some(angle)) = (place(&draft.board, item), angle(&draft.board, item)) else {
                return Ok(false);
            };
            let angle = to - angle;
            draft.carry(&[item], Motion::Turn { about: at, angle });
        }
        (Setting::Side(side), Item::Footprint(n)) => {
            let part = &draft.board.footprints[n as usize];
            if part.side != *side {
                let at = part.place.at;
                draft.carry(&[item], Motion::Over(at));
            }
        }
        (Setting::Width(width), Item::Track(n)) => draft.track(n).width = *width,
        (Setting::Width(width), Item::Shape(n)) => draft.shape(n).width = *width,
        (Setting::ViaSize(size), Item::Via(n)) => {
            let via = draft.via(n);
            check_hole(*size, via.drill)?;
            via.size = *size;
        }
        (Setting::ViaDrill(drill), Item::Via(n)) => {
            let via = draft.via(n);
            check_hole(via.size, *drill)?;
            via.drill = *drill;
        }
        (Setting::Cover(cover), Item::Via(n)) => draft.via(n).cover = *cover,
        (Setting::CoverPart(part, to), Item::Via(n)) => part.set(&mut draft.via(n).cover, *to),
        (Setting::Layer(layer), _) => return set_layer(draft, item, *layer),
        (Setting::Area(to), Item::Zone(n)) => return set_area(draft, n, to),
        (Setting::Text(to), Item::Text(n)) => return set_text(draft, n, to),
        (Setting::Fill(fill), Item::Shape(n)) => return set_fill(draft, n, *fill),
        (Setting::Net(net), _) => return Ok(set_net(draft, item, *net)),
        (Setting::DoNotFit(on), Item::Footprint(n)) => draft.part(n).flags.do_not_fit = *on,
        (Setting::InPartsList(on), Item::Footprint(n)) => draft.part(n).flags.not_in_bom = !on,
        (Setting::InPositions(on), Item::Footprint(n)) => draft.part(n).flags.not_in_positions = !on,
        (Setting::TestPoint(on), Item::Footprint(n)) => return Ok(set_test_point(draft, n, *on)),
        (Setting::Models(library, models), Item::Footprint(n)) => {
            let part = draft.part(n);
            (part.library, part.models) = (library.clone(), models.clone());
        }
        (Setting::BackDrill(side, to), _) => return set_back_drill(draft, item, *side, &|_| Some(*to)),
        (Setting::BackDrillWidth(side, width), _) => {
            let widened = |old: Option<BackDrill>| old.map(|drill| Some(BackDrill { width: *width, ..drill }));
            return set_back_drill(draft, item, *side, &widened);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Gives a field of a part another value. Says whether it has the field.
pub(super) fn set_property(draft: &mut Draft, part: u32, name: &str, words: &Arc<str>) -> Result<bool, Error> {
    let found = &draft.board.footprints[part as usize].properties;
    let Some(place) = found.iter().position(|p| &*p.name == name) else {
        return Ok(false);
    };
    let f = draft.part(part);
    // Drawn letters that the file worked out no longer hold, here and wherever the property is quoted.
    let variable = format!("${{{}}}", name.to_uppercase());
    let texts = f
        .properties
        .iter_mut()
        .filter_map(|p| p.text.as_mut())
        .chain(&mut f.texts);
    texts
        .filter(|t| t.text.contains(&variable))
        .for_each(|t| t.outlines = None);
    let property = &mut f.properties[place];
    property.value = words.clone();
    if let Some(t) = property.text.as_mut().filter(|t| t.text != *words) {
        t.text = words.clone();
        t.outlines = None;
    }
    Ok(true)
}

/// The place on the board of what has one.
fn place(board: &Board, item: Item) -> Option<Point> {
    Some(match item {
        Item::Footprint(n) => board.footprints[n as usize].place.at,
        Item::Via(n) => board.vias[n as usize].at,
        Item::Text(n) => board.texts[n as usize].at,
        Item::Property(f, _) => board.footprints[f as usize].place.apply(item.property(board)?.at),
        _ => return None,
    })
}

fn angle(board: &Board, item: Item) -> Option<f64> {
    Some(match item {
        Item::Footprint(n) => board.footprints[n as usize].place.angle,
        Item::Text(n) => board.texts[n as usize].angle,
        Item::Property(..) => item.property(board)?.angle,
        _ => return None,
    })
}

fn set_layer(draft: &mut Draft, item: Item, layer: LayerId) -> Result<bool, Error> {
    let copper = is_copper(&draft.board, layer);
    match item {
        Item::Track(n) if copper => draft.track(n).layer = layer,
        Item::Track(_) => return Err(Error::Unfit("Tracks must be on a copper layer.")),
        Item::Shape(n) => {
            let shape = draft.shape(n);
            shape.layer = layer;
            if !copper {
                shape.net = NetId::NONE;
            }
        }
        Item::Text(n) => {
            let was_below = is_read_from_below(&draft.board, draft.board.texts[n as usize].layer);
            let below = is_read_from_below(&draft.board, layer);
            let text = draft.text(n);
            text.layer = layer;
            // A text that goes to the other side is read from there, as KiCad turns it.
            if below != was_below {
                text.style.mirrored = below;
                text.outlines = None;
            }
        }
        Item::Zone(n) => {
            let zone = draft.zone(n);
            zone.layers = std::iter::once(layer).collect();
            // Copper on another layer says nothing about this one, so the zone waits for a new filling.
            zone.fills.retain(|f| f.layer == layer);
            if !copper {
                zone.net = NetId::NONE;
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Fills a circle, box or outline, or empties it. Lines and arcs have no inside.
fn set_fill(draft: &mut Draft, n: u32, fill: Fill) -> Result<bool, Error> {
    let shape = &draft.board.shapes[n as usize];
    if matches!(
        shape.kind,
        ShapeKind::Line { .. } | ShapeKind::Arc(_) | ShapeKind::Bezier(_)
    ) {
        return Ok(false);
    }
    check_shape(&Shape { fill, ..shape.clone() })?;
    draft.shape(n).fill = fill;
    Ok(true)
}

fn set_net(draft: &mut Draft, item: Item, net: NetId) -> bool {
    match item {
        Item::Track(n) => draft.track(n).net = net,
        Item::Via(n) => {
            let via = draft.via(n);
            // A net that somebody chose is not to be taken back by what the via touches.
            (via.net, via.free) = (net, net != NetId::NONE);
        }
        Item::Zone(n) => {
            let zone = &draft.board.zones[n as usize];
            if zone.keepout.is_some() || !zone.layers.iter().any(|l| is_copper(&draft.board, l)) {
                return false;
            }
            draft.zone(n).net = net;
        }
        Item::Shape(n) if is_copper(&draft.board, draft.board.shapes[n as usize].layer) => draft.shape(n).net = net,
        _ => return false,
    }
    true
}

fn is_mask(board: &Board, shape: u32) -> bool {
    let layer = board.shapes[shape as usize].layer;
    board
        .layers
        .get(layer.0 as usize)
        .is_some_and(|l| l.kind == LayerKind::Mask)
}

/// Changes a track or drawing on copper together with the opening above it in the mask.
fn set_with_mask(draft: &mut Draft, item: Item, mask: u32, to: &Setting) -> Result<bool, Error> {
    let main = |board: &Board| match item {
        Item::Track(n) => (board.tracks[n as usize].width, board.tracks[n as usize].layer),
        Item::Shape(n) => (board.shapes[n as usize].width, board.shapes[n as usize].layer),
        _ => (0, LayerId(0)),
    };
    let (old_width, old_layer) = main(&draft.board);
    if !set_one(draft, item, to)? {
        return Ok(false);
    }
    let (width, layer) = main(&draft.board);
    draft.shape(mask).width += width - old_width;
    if layer == old_layer {
        return Ok(true);
    }
    if layer != draft.sides.opposite(old_layer) {
        return Err(Error::Unfit("Only outer copper layers have solder mask."));
    }
    let other = draft.sides.opposite(draft.board.shapes[mask as usize].layer);
    draft.shape(mask).layer = other;
    Ok(true)
}
