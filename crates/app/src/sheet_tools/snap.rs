//! Where a click with a tool lands: on the end of a pin or a wire if one is near, then on a wire, then on the grid.

use ecad_model::{Nm, Point, Wire, WireKind};
use ecad_nets::{Item, Page, is_bus, pins};

use gpui::App;

use crate::{drawings::schematic::GRID, editing::places::snapped, workspace::Workspace};

/// How near the end of something is for it to catch the pointer. The next points of the grid stay in reach.
const REACH: f64 = 900_000.;
/// The least on screen, in points, as nobody can aim closer than that with the whole sheet in view. It never gets as
/// far as the next pin, which is 2.54 mm away as a rule.
const ON_SCREEN: f64 = 6.;
const WIDEST: f64 = 2_000_000.;

/// A place for a click, and what it would join there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Landing {
    pub at: Point,
    pub joins: Option<Item>,
}

impl Workspace {
    /// Where a click at a place on the sheet lands with the tool in hand.
    pub(crate) fn click_lands(&self, at: Point, cx: &App) -> Landing {
        let kind = if self.tool == "bus" {
            WireKind::Bus
        } else {
            WireKind::Wire
        };
        self.lands_on(at, kind, cx)
    }

    /// The same for something that joins wires or buses, whatever tool is in hand.
    pub(crate) fn lands_on(&self, at: Point, kind: WireKind, cx: &App) -> Landing {
        let page = Page::new(&self.design.schematic, self.sheet);
        page.map_or(on_grid(at), |page| landing(&page, at, kind, self.pin_reach(cx)))
    }

    /// How near the end of something is at this zoom for it to catch the pointer.
    pub(super) fn pin_reach(&self, cx: &App) -> f64 {
        let eye = &self.sheet_canvas.read(cx).drawer().eye;
        let [from, to] = [Point::ZERO, Point::new(GRID, 0)].map(|p| eye.on_canvas(p)[0]);
        (ON_SCREEN * GRID as f64 / (to - from).abs()).clamp(REACH, WIDEST)
    }
}

fn on_grid(at: Point) -> Landing {
    Landing {
        at: snapped(at, GRID),
        joins: None,
    }
}

/// `kind` says whether wires are looked for or buses.
fn landing(page: &Page, at: Point, kind: WireKind, reach: f64) -> Landing {
    let mut nearest: Option<(f64, Landing)> = None;
    each_end(page, kind, &mut |end, item| {
        let far = end.distance(at);
        // Of two at one place the first is what people mean: a pin before the wire that ends on it.
        if far <= reach && nearest.is_none_or(|(least, _)| far < least) {
            nearest = Some((
                far,
                Landing {
                    at: end,
                    joins: Some(item),
                },
            ));
        }
    });
    let on_wire = || {
        let wires = (0..).zip(page.sheet().wires.iter()).filter(|(_, w)| w.kind == kind);
        let mut places = wires.filter_map(|(n, wire)| Some((on_wire(wire, at)?, n)));
        places.next().map(|(at, n)| Landing {
            at,
            joins: Some(Item::Wire(n)),
        })
    };
    let nearest = nearest.map(|(_, landing)| landing);
    nearest.or_else(on_wire).unwrap_or(on_grid(at))
}

/// Everything with an end that a wire or a bus joins.
fn each_end(page: &Page, kind: WireKind, add: &mut dyn FnMut(Point, Item)) {
    let sheet = page.sheet();
    for (n, symbol) in (0..).zip(sheet.symbols.iter()) {
        let pins = pins(sheet, symbol, page.unit(symbol));
        (0..)
            .zip(pins)
            .for_each(|(k, pin)| add(symbol.apply(pin.at), Item::Pin(n, k)));
    }
    let is_kind = |text: &str| is_bus(text) == (kind == WireKind::Bus);
    for (n, child) in (0..).zip(sheet.children.iter()) {
        let pins = (0..).zip(&child.pins).filter(|(_, pin)| is_kind(&pin.text));
        pins.for_each(|(k, pin)| add(pin.at, Item::SheetPin(n, k)));
    }
    for (n, (from, to)) in (0..).zip(sheet.bus_entries.iter()) {
        add(*from, Item::BusEntry(n));
        add(*to, Item::BusEntry(n));
    }
    for (n, wire) in (0..).zip(sheet.wires.iter()).filter(|(_, w)| w.kind == kind) {
        add(wire.start, Item::Wire(n));
        add(wire.end, Item::Wire(n));
    }
    let labels = (0..).zip(sheet.labels.iter()).filter(|(_, label)| is_kind(&label.text));
    labels.for_each(|(n, label)| add(label.at, Item::Label(n)));
}

/// The place on a wire that is nearest, in steps of the grid along it. `None` when the wire is not under the pointer.
fn on_wire(wire: &Wire, at: Point) -> Option<Point> {
    let (from, to) = (wire.start, wire.end);
    let step = snapped(at, GRID);
    let along = |v: Nm, a: Nm, b: Nm| v.clamp(a.min(b), a.max(b));
    let place = if from.y == to.y {
        Point::new(along(step.x, from.x, to.x), from.y)
    } else if from.x == to.x {
        Point::new(from.x, along(step.y, from.y, to.y))
    } else {
        // Few of the points of a slanted wire are on the grid, and a wire can only join it at those.
        let (way, off) = (to - from, step - from);
        let is_on = i128::from(way.x) * i128::from(off.y) == i128::from(way.y) * i128::from(off.x);
        let is_between = along(step.x, from.x, to.x) == step.x && along(step.y, from.y, to.y) == step.y;
        (is_on && is_between).then_some(step)?
    };
    let off = place - at;
    (off.x.abs().max(off.y.abs()) <= GRID / 2 + 1).then_some(place)
}

/// The way that leads off from what ends at a place: from the end of a wire, or away from the body of a part. `None`
/// in the middle of a wire or in open space. The flag says that the place is on a wire that stands upright.
pub(super) fn way_off(page: &Page, at: Point) -> (Option<Point>, bool) {
    let sheet = page.sheet();
    let ends = |w: &&Wire| on_wire(w, at) == Some(at);
    if let Some(wire) = sheet.wires.iter().find(ends) {
        let upright = wire.start.x == wire.end.x;
        let off = match () {
            _ if wire.end == at => Some(wire.end - wire.start),
            _ if wire.start == at => Some(wire.start - wire.end),
            _ => None,
        };
        return (off, upright);
    }
    let of_symbols = sheet.symbols.iter().find_map(|symbol| {
        let mut pins = pins(sheet, symbol, page.unit(symbol));
        let pin = pins.find(|pin| symbol.apply(pin.at) == at)?;
        let body = pin.at + Point::new(GRID, 0).rotated(pin.angle);
        Some(at - symbol.apply(body))
    });
    let off = of_symbols.or_else(|| {
        let child = sheet.children.iter().find(|c| c.pins.iter().any(|pin| pin.at == at))?;
        Some(Point::new(if at.x == child.at.x { -GRID } else { GRID }, 0))
    });
    (off, off.is_some_and(|off| off.x == 0))
}
