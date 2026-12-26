//! What one net or several ask for and what counts for them, worked out once for all the pictures until either changes.

use std::collections::BTreeMap;

use ecad_model::{LayerId, NetId, Nm, PadJoin, Topology};
use ecad_rules::{Constraint, NetRules, Origin, Rules};

use super::figures::{NetFigure, ROWS};

/// What all the nets have. `None` where they differ.
pub(super) type Alike<T> = Option<T>;

/// The names of the rows that are no figures.
pub(super) const LAYERS: &str = "Layers";
pub(super) const PADS: &str = "Pads";
pub(super) const LOOPS: &str = "Remove loops";
pub(super) const TOPOLOGY: &str = "Topology";

pub(super) struct Shown {
    figures: BTreeMap<NetFigure, ShownFigure>,
    pub layers: Vec<ShownLayer>,
    pub join: Alike<Option<PadJoin>>,
    pub join_in_force: Alike<Option<(PadJoin, Origin)>>,
    pub keeps_loops: Alike<bool>,
    pub hides_ratsnest: Alike<bool>,
    pub topology: Alike<Topology>,
    /// The rows that any of the nets has something of its own in.
    set: Vec<&'static str>,
}

pub(super) struct ShownFigure {
    /// What the nets ask for themselves.
    pub own: Alike<Option<Nm>>,
    pub in_force: Alike<Option<(Nm, Origin)>>,
}

pub(super) struct ShownLayer {
    pub layer: LayerId,
    /// Whether tracks may be there.
    pub on: Alike<bool>,
    /// Another rule that keeps one of the nets off it.
    pub by: Option<Origin>,
}

impl Shown {
    pub fn new(rules: &Rules, nets: &[NetId]) -> Self {
        let own: Vec<NetRules> = nets.iter().map(|&net| rules.net_rules(net)).collect();
        let has = |is_set: &dyn Fn(&NetRules) -> bool| own.iter().any(is_set);
        let rows = ROWS
            .iter()
            .filter(|row| has(&|own| row.is_set(own)))
            .map(|row| row.name);
        let others = [
            (LAYERS, has(&|own| own.layers_off.iter().next().is_some())),
            (PADS, has(&|own| own.join.is_some())),
            (LOOPS, has(&|own| own.routing.keeps_loops)),
            (TOPOLOGY, has(&|own| own.routing.topology != Topology::Shortest)),
        ];
        Self {
            set: rows
                .chain(others.iter().filter(|(_, is_set)| *is_set).map(|(name, _)| *name))
                .collect(),
            figures: figures_of(rules, nets, &own),
            layers: layers_of(rules, nets),
            join: alike(own.iter().map(|own| own.join)),
            join_in_force: alike(nets.iter().map(|&net| rules.join_in_force(net))),
            keeps_loops: alike(own.iter().map(|own| own.routing.keeps_loops)),
            hides_ratsnest: alike(own.iter().map(|own| own.routing.hides_ratsnest)),
            topology: alike(own.iter().map(|own| own.routing.topology.clone())),
        }
    }

    pub fn figure(&self, figure: NetFigure) -> &ShownFigure {
        &self.figures[&figure]
    }

    /// Whether any of the nets has something of its own in a row.
    pub fn is_set(&self, row: &str) -> bool {
        self.set.contains(&row)
    }

    /// How many of these rows that goes for, in words. Nothing for none.
    pub fn count(&self, rows: &[&str]) -> String {
        match rows.iter().filter(|row| self.is_set(row)).count() {
            0 => String::new(),
            count => format!("{count} set"),
        }
    }
}

fn alike<T: PartialEq>(mut all: impl Iterator<Item = T>) -> Alike<T> {
    let first = all.next()?;
    all.all(|other| other == first).then_some(first)
}

fn figures_of(rules: &Rules, nets: &[NetId], own: &[NetRules]) -> BTreeMap<NetFigure, ShownFigure> {
    let mut asked: Vec<Constraint> = NetFigure::ALL.iter().filter_map(|figure| figure.constraint()).collect();
    asked.dedup();
    let found: Vec<_> = asked
        .into_iter()
        .map(|constraint| {
            let of = |&net: &NetId| rules.in_force(net, constraint, None);
            (constraint, nets.iter().map(of).collect::<Vec<_>>())
        })
        .collect();
    let shown = |figure: NetFigure| {
        let in_force = found.iter().find(|(of, _)| Some(*of) == figure.constraint());
        let in_force = in_force.map(|(_, all)| alike(all.iter().map(|found| figure.in_force(found))));
        let shown = ShownFigure {
            own: alike(own.iter().map(|own| figure.of(own))),
            // What only the net can say has nothing else behind it.
            in_force: in_force.unwrap_or(Some(None)),
        };
        (figure, shown)
    };
    NetFigure::ALL.into_iter().map(shown).collect()
}

fn layers_of(rules: &Rules, nets: &[NetId]) -> Vec<ShownLayer> {
    let layer = |layer: LayerId| {
        let off: Vec<Option<Origin>> = nets.iter().map(|&net| rules.layer_off(net, layer)).collect();
        ShownLayer {
            layer,
            on: alike(off.iter().map(Option::is_none)),
            by: off.into_iter().flatten().find(|by| *by != Origin::Net),
        }
    };
    rules.board().copper().map(layer).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_all_have_is_alike() {
        assert_eq!(alike([1, 1, 1].into_iter()), Some(1));
        assert_eq!(alike([1, 1, 2].into_iter()), None);
        assert_eq!(alike(std::iter::empty::<i32>()), None);
    }
}
