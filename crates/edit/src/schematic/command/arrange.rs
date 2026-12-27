//! Moving, turning, mirroring, aligning and locking.

use std::collections::HashSet;
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::Item;

use super::{Error, Pivot, Wires};
use crate::schematic::contacts;
use crate::schematic::draft::{Draft, check_place};
use crate::schematic::item::{Picked, SheetItem, by_sheet};
use crate::schematic::motion::{Motion, carry};
use crate::schematic::wiring::{drag, drag_corner, tidy};
use crate::schematic::work::Work;
use crate::{Axis, Edge};

pub(super) fn shift(draft: &mut Draft, items: &[SheetItem], by: Point, wires: Wires) -> Result<(), Error> {
    check_place(by)?;
    each(draft, items, |work, free| {
        put(work, &Picked::of(work, free)?, Motion::Shift(by), wires);
        Ok(())
    })
}

/// Moves the ends of wires that stand at a place, of which one is the wire's.
pub(super) fn move_corner(draft: &mut Draft, wire: SheetItem, at: Point, by: Point) -> Result<(), Error> {
    check_place(at + by)?;
    each(draft, &[wire], |work, _| {
        drag_corner(work, at, at + by);
        Ok(())
    })
}

pub(super) fn turn(
    draft: &mut Draft,
    items: &[SheetItem],
    clockwise: bool,
    about: Pivot,
    wires: Wires,
) -> Result<(), Error> {
    let quarters = if clockwise { 3 } else { 1 };
    about_pivot(
        draft,
        items,
        &[Motion::Turn(Point::ZERO)].repeat(quarters),
        about,
        wires,
    )
}

pub(super) fn mirror(
    draft: &mut Draft,
    items: &[SheetItem],
    along: Axis,
    about: Pivot,
    wires: Wires,
) -> Result<(), Error> {
    let motion = match along {
        Axis::X => Motion::Flip(Point::ZERO),
        Axis::Y => Motion::Topple(Point::ZERO),
    };
    about_pivot(draft, items, &[motion], about, wires)
}

/// Goes through motions one after the other, about one place or each item about its own.
fn about_pivot(
    draft: &mut Draft,
    items: &[SheetItem],
    motions: &[Motion],
    about: Pivot,
    wires: Wires,
) -> Result<(), Error> {
    if let Pivot::Point(p) = about {
        check_place(p)?;
    }
    each(draft, items, |work, free| {
        let groups: Vec<Vec<SheetItem>> = match about {
            Pivot::Point(_) => vec![free.to_vec()],
            Pivot::Each => free.iter().map(|&i| vec![i]).collect(),
        };
        // Items by what they are now, since wires that are stretched may move others in their lists.
        let mut turns = Vec::new();
        for group in groups {
            let pivot = match about {
                Pivot::Point(p) => p,
                Pivot::Each => anchor(work, group[0].item).unwrap_or_default(),
            };
            turns.push((Picked::of(work, &group)?, pivot));
        }
        for (picked, pivot) in turns {
            put_all(work, &picked, motions.iter().map(|m| m.about(pivot)), wires);
        }
        Ok(())
    })
}

/// Carries out motions one after the other. Wires stretch only once, over all of them.
fn put_all(work: &mut Work, picked: &Picked, motions: impl Iterator<Item = Motion>, wires: Wires) {
    let motions: Vec<Motion> = motions.collect();
    let wires = if swaps_pins(work, picked, &motions) {
        Wires::Leave
    } else {
        wires
    };
    match (wires, &motions[..]) {
        (Wires::Follow(corners), motions) => drag(work, picked, motions, corners),
        (Wires::Leave, motions) => motions.iter().for_each(|&m| leave(work, picked, m)),
    }
}

/// Whether something is mirrored whose pins only change places with each other, such as a resistor. It is turned over
/// where it stands, as in KiCad, since wires that went along would cross over it.
fn swaps_pins(work: &Work, picked: &Picked, motions: &[Motion]) -> bool {
    let [motion @ (Motion::Flip(_) | Motion::Topple(_))] = motions else {
        return false;
    };
    let contacts = contacts::all(work);
    let picked = contacts.iter().filter(|c| picked.whole.contains(&c.src));
    if picked.clone().any(|c| c.kind != contacts::Kind::Pin) {
        return false;
    }
    let places: HashSet<Point> = picked.map(|c| c.at).collect();
    let mirrored: HashSet<Point> = places.iter().map(|&at| motion.place(at)).collect();
    places == mirrored
}

fn put(work: &mut Work, picked: &Picked, motion: Motion, wires: Wires) {
    put_all(work, picked, std::iter::once(motion), wires);
}

/// Moves things without their wires, and tidies where they were and where they are.
fn leave(work: &mut Work, picked: &Picked, motion: Motion) {
    let places = |work: &Work| -> Vec<Point> {
        let of_picked = |c: &contacts::Contact| {
            picked.whole.contains(&c.src) || c.pin.is_some_and(|pin| picked.pins.contains(&(c.src, pin)))
        };
        contacts::all(work)
            .into_iter()
            .filter(of_picked)
            .map(|c| c.at)
            .collect()
    };
    let mut touched = places(work);
    carry(work, picked, motion);
    touched.extend(places(work));
    tidy(work, touched, &picked.whole);
}

/// Works on the items of each sheet that are not locked.
pub(super) fn each(
    draft: &mut Draft,
    items: &[SheetItem],
    mut change: impl FnMut(&mut Work, &[SheetItem]) -> Result<(), Error>,
) -> Result<(), Error> {
    for (sheet, items) in by_sheet(draft.before(), items)? {
        let work = draft.sheet(sheet)?;
        let mut free = Vec::new();
        let mut locked = Vec::new();
        for item in items {
            let src = work.src(item.item).ok_or(Error::NoItem(item))?;
            let list = if work.locked.contains(&src) {
                &mut locked
            } else {
                &mut free
            };
            list.push(item);
        }
        if !free.is_empty() {
            change(work, &free)?;
        }
        draft.locked.extend(locked);
    }
    Ok(())
}

pub(super) fn lock(draft: &mut Draft, items: &[SheetItem], locked: bool) -> Result<(), Error> {
    for (sheet, items) in by_sheet(draft.before(), items)? {
        let work = draft.sheet(sheet)?;
        let srcs: Option<Vec<u32>> = items.iter().map(|i| work.src(i.item)).collect();
        let srcs = srcs.ok_or(Error::NoItem(items[0]))?;
        let mut all: HashSet<u32> = (*work.locked).clone();
        if locked {
            all.extend(srcs);
        } else {
            all.retain(|src| !srcs.contains(src));
        }
        work.locked = Arc::new(all);
    }
    Ok(())
}

pub(super) fn align(draft: &mut Draft, items: &[SheetItem], to: Edge, wires: Wires) -> Result<(), Error> {
    for (sheet, items) in by_sheet(draft.before(), items)? {
        let work = draft.sheet(sheet)?;
        let mut boxes = Vec::new();
        for &item in &items {
            let picked = Picked::of(work, &[item])?;
            let src = work.src(item.item).ok_or(Error::NoItem(item))?;
            boxes.push((
                item,
                picked,
                extent(work, item.item).unwrap_or(Rect::EMPTY),
                work.locked.contains(&src),
            ));
        }
        let fixed: Vec<Rect> = boxes.iter().filter(|b| b.3).map(|b| b.2).collect();
        let by = if fixed.is_empty() {
            boxes.iter().map(|b| b.2).collect()
        } else {
            fixed
        };
        let around = by.into_iter().fold(Rect::EMPTY, Rect::union);
        let mut locked = Vec::new();
        for (item, picked, own, is_locked) in boxes {
            if is_locked {
                locked.push(item);
                continue;
            }
            let shift = to_edge(own, around, to);
            if shift != Point::ZERO {
                put(work, &picked, Motion::Shift(shift), wires);
            }
        }
        draft.locked.extend(locked);
    }
    Ok(())
}

/// How far a box goes to line up with another.
fn to_edge(own: Rect, around: Rect, to: Edge) -> Point {
    let middle = |r: Rect| Point::new((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2);
    let (x, y) = match to {
        Edge::Left => (around.min.x - own.min.x, 0),
        Edge::Centre => (on_grid(middle(around).x - middle(own).x), 0),
        Edge::Right => (around.max.x - own.max.x, 0),
        Edge::Top => (0, around.min.y - own.min.y),
        Edge::Middle => (0, on_grid(middle(around).y - middle(own).y)),
        Edge::Bottom => (0, around.max.y - own.max.y),
    };
    Point::new(x, y)
}

/// The nearest whole number of steps of KiCad's usual grid. Wires only meet pins on it, so nothing may be put
/// between.
fn on_grid(v: Nm) -> Nm {
    const GRID: Nm = 1_270_000;
    (v + GRID / 2).div_euclid(GRID) * GRID
}

/// The place an item turns about when it turns about itself.
fn anchor(work: &Work, item: Item) -> Option<Point> {
    let around = extent(work, item)?;
    if around.min == around.max {
        return Some(around.min);
    }
    Some(Point::new(
        on_grid((around.min.x + around.max.x) / 2),
        on_grid((around.min.y + around.max.y) / 2),
    ))
}

/// The box an item is aligned by: only its place for what joins wires there.
fn extent(work: &Work, item: Item) -> Option<Rect> {
    let sized = |at: Point, (wide, high): (Nm, Nm)| Rect::around([at, at + Point::new(wide, high)]);
    Some(match item {
        Item::Symbol(n) | Item::Pin(n, _) => Rect::around([work.symbols.get(n as usize)?.place.at]),
        Item::Field(n, k) => Rect::around([work.symbols.get(n as usize)?.properties.get(k as usize)?.text.at]),
        Item::Wire(n) => work.wires.get(n as usize).map(|w| Rect::around([w.start, w.end]))?,
        Item::Junction(n) => Rect::around([work.junctions.get(n as usize)?.at]),
        Item::NoConnect(n) => Rect::around([work.crosses.get(n as usize)?.at]),
        Item::BusEntry(n) => work.entries.get(n as usize).map(|e| Rect::around([e.from, e.to]))?,
        Item::Label(n) => Rect::around([work.labels.get(n as usize)?.at]),
        Item::Sheet(n) => work.children.get(n as usize).map(|c| sized(c.at, c.size))?,
        Item::SheetPin(n, k) => Rect::around([work.children.get(n as usize)?.pins.get(k as usize)?.at]),
        Item::Shape(n) => {
            let shape = work.shapes.get(n as usize)?;
            if let ShapeKind::Circle { centre, radius } = shape.kind {
                let reach = Point::new(radius, radius);
                return Some(Rect::around([centre - reach, centre + reach]));
            }
            // Lines of one drawing go together.
            let own = work.shapes.iter().filter(|other| other.src == shape.src);
            let mut around = Rect::EMPTY;
            own.for_each(|line| line.kind.clone().each_point(|p| around.add(*p)));
            around
        }
        Item::Text(n) => work
            .texts
            .get(n as usize)
            .map(|t| sized(t.at, t.boxed.unwrap_or_default()))?,
        Item::Picture(n) => work.pictures.get(n as usize)?.area(),
        Item::Table(n) => work.tables.get(n as usize)?.area(),
        Item::Cell(n, k) => work.tables.get(n as usize)?.cell_area(k as usize),
    })
}
