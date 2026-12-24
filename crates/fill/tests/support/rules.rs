//! Clearances as KiCad works them out without custom rules: from net classes, from the settings of
//! areas, pads and footprints, and from the limits of the board.

use ecad_fill::{Ask, Item, Part};
use ecad_model::{Board, Footprint, MM, NetId, Nm, Pad};

pub struct Rules {
    /// For each net.
    nets: Vec<Nm>,
    /// Between any copper.
    least: Nm,
    pub hole: Nm,
    edge: Nm,
    pub largest: Nm,
}

impl Rules {
    pub fn new(board: &Board) -> Self {
        let usual = board.classes.first().and_then(|c| c.clearance).unwrap_or(MM / 5);
        let class = |n: u32| board.classes.get(n as usize).and_then(|c| c.clearance);
        let nets: Vec<Nm> = board.nets.iter().map(|n| class(n.class).unwrap_or(usual)).collect();
        let least = board.limits.clearance.unwrap_or(0);
        let hole = board.limits.hole_clearance.unwrap_or(MM / 4);
        let edge = board.limits.edge_clearance.unwrap_or(MM / 2);
        let areas = board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones));
        let own = areas.map(|z| z.clearance);
        let parts = board
            .footprints
            .iter()
            .flat_map(|f| f.pads.iter().filter_map(|p| p.clearance.or(f.clearance)));
        let largest = own
            .chain(parts)
            .chain(nets.iter().copied())
            .chain([usual, least, hole, edge])
            .max();
        Self {
            nets,
            least,
            hole,
            edge,
            largest: largest.unwrap_or(0),
        }
    }

    fn of_net(&self, net: NetId) -> Nm {
        self.nets.get(net.0 as usize).copied().unwrap_or(0)
    }

    pub fn clearance(&self, _: &Board, ask: &Ask) -> Option<Nm> {
        let own = match ask.item {
            Item::Pad(footprint, pad, _) => pad.clearance.or(footprint.clearance).filter(|&c| c != 0),
            _ => None,
        };
        if ask.part != Part::Edge && tied(ask) {
            return Some(0);
        }
        Some(match ask.part {
            Part::Edge => self.edge,
            Part::Hole => own.map_or(self.hole, |c| c.max(self.hole)),
            Part::Copper => own.map_or_else(|| self.between(ask), |c| c.max(self.least)),
        })
    }

    fn between(&self, ask: &Ask) -> Nm {
        let area = match ask.item {
            Item::Area(other) => other.clearance.max(ask.area.clearance),
            _ => ask.area.clearance,
        };
        let nets = self.of_net(ask.area.net).max(self.of_net(ask.item.net()));
        area.max(nets).max(self.least)
    }
}

/// Whether a net tie joins the item to the area's net on purpose.
fn tied(ask: &Ask) -> bool {
    let has_net = |f: &Footprint, number: &str| f.pads.iter().any(|p| &*p.number == number && p.net == ask.area.net);
    let tie = |f: &Footprint, pad: Option<&Pad>| {
        let groups = f.net_ties.iter();
        let mut groups = groups.filter(|g| pad.is_none_or(|p| g.contains(&p.number)));
        groups.any(|g| g.iter().any(|number| has_net(f, number)))
    };
    match ask.item {
        Item::Pad(footprint, pad, _) => tie(footprint, Some(pad)),
        Item::Shape(Some(footprint), _) => tie(footprint, None),
        _ => false,
    }
}
