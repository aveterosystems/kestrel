//! What is laid for each net: how wide its tracks are on each layer, how narrow they may get at a pad, and its via.
//! Nets that the rules treat alike share one brush, as what is in the way is worked out for each brush.

use std::collections::{BTreeMap, BTreeSet};

use ecad_connect::{ground_layers, grounds_on};
use ecad_model::{LayerId, NetId, Nm, ViaKind};
use ecad_rules::{Constraint, Item};

use crate::many::widths::trunks::{BROADER, Trunks};
use crate::neck_length;
use crate::room::{BESIDE, NOWHERE};
use crate::route::{drill, widths};
use crate::tool::{Drill, Pen, Tool, half_up};
use crate::world::World;

/// How far from its pads a track may be narrower, for nets that do not say it themselves and that need no more.
const USUAL_NECK: Nm = 1_000_000;

/// No track is thinner where the project gives no least width. Most makers of boards go down to 0.1 mm at their usual
/// price.
const THINNEST: Nm = 100_000;

/// A via through a board of 1.6 mm has 1.3 nH (Johnson and Graham, *High-Speed Digital Design*, 1993, chapter 7), and so
/// have about 2 mm of a thin track over a plane on the far side.
const GROUND_VIA: Nm = 2_000_000;

/// How freely a net may be narrow. It gets more only where it has no way otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::many) enum Freedom {
    /// Near its pads, and nowhere for longer than its heat allows.
    #[default]
    Near,
    /// As far from its pads as its heat allows, and with a smaller via there.
    Far,
    /// However long that gets along the copper. Such necks are told.
    AnyLength,
}

impl Freedom {
    pub fn next(self) -> Self {
        match self {
            Self::Near => Self::Far,
            Self::Far | Self::AnyLength => Self::AnyLength,
        }
    }
}

/// A track of nets that the rules treat alike.
#[derive(Clone, Debug)]
pub(in crate::many) struct Track {
    /// How wide it is on each layer of the grid.
    pub widths: Vec<Nm>,
    /// The nets that are laid with it.
    pub nets: Vec<NetId>,
}

#[derive(Clone, Debug)]
pub(in crate::many) struct Via {
    pub drill: Drill,
    /// How far the middles of two of one net stay apart.
    pub beside: Nm,
    pub nets: Vec<NetId>,
}

/// The brushes of one net, by their places in [`Brushes`].
#[derive(Clone, Copy, Debug)]
pub(in crate::many) struct Own {
    pub net: NetId,
    pub wide: usize,
    /// The narrower track, and how far from the pads of the net it may go.
    pub narrow: Option<(usize, Nm)>,
    /// How long a neck may be along the copper, if that counts.
    pub longest: Option<Nm>,
    pub via: usize,
    /// The smaller via that it may have where its track may be narrow.
    pub small_via: Option<usize>,
    /// The most that a via may count, in track. Ground that lies beneath is reached by one, not by a long track.
    pub via_worth: Option<Nm>,
    /// How many times more its way counts than that of the thinnest net.
    pub weight: f32,
}

impl Own {
    /// Whether the narrower track may go anywhere on the board.
    pub fn is_narrow_anywhere(&self) -> bool {
        self.narrow.is_some_and(|(_, far)| far == Nm::MAX)
    }

    pub fn track(&self, is_narrow: bool) -> usize {
        self.narrow
            .filter(|_| is_narrow)
            .map_or(self.wide, |(narrow, _)| narrow)
    }

    pub fn via(&self, is_small: bool) -> usize {
        self.small_via.filter(|_| is_small).unwrap_or(self.via)
    }
}

#[derive(Clone, Debug, Default)]
pub(in crate::many) struct Brushes {
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    /// In the order of the nets that were asked for.
    pub of: Vec<Own>,
}

/// `Widths` has a nanometre as the least where the rules say nothing.
fn least_of(size: &crate::route::Widths) -> Nm {
    if size.least > 1 { size.least } else { THINNEST }
}

/// What the rules ask between a net and others, which is alike for nets that are treated alike.
type Likeness = Vec<Nm>;

impl Brushes {
    /// Nets that `freedom` says nothing of have the least.
    pub fn new(
        world: &World,
        nets: &[NetId],
        layers: &[LayerId],
        (freedom, trunks): (&BTreeMap<NetId, Freedom>, &Trunks),
    ) -> Self {
        let mut all = Self::default();
        let mut alike: (Vec<Likeness>, Vec<Likeness>) = Default::default();
        let grounds = grounds_on(world.board(), &ground_layers(world.board()));
        let (copper, smallest) = (neck_length::copper(world.board()), smallest_via(world));
        for &net in nets {
            let like = likeness(world, net, nets, layers);
            let sizes: Vec<_> = layers.iter().map(|&layer| widths(world, net, layer, NOWHERE)).collect();
            let broad = |(size, &layer): (&crate::route::Widths, &LayerId)| match trunks.is_broad(net, layer) {
                true => size.usual * BROADER,
                false => size.usual,
            };
            let full: Vec<Nm> = sizes.iter().zip(layers).map(broad).collect();
            let neck = world.board().neck_of(net);
            let freedom = freedom.get(&net).copied().unwrap_or_default();
            let is_cramped = freedom > Freedom::Near;
            // All that a trunk carries goes through its narrowest place, so there it's no thinner than other supplies.
            let least = |(n, size): (usize, &crate::route::Widths)| match trunks.is_broad(net, layers[n]) {
                true if !is_cramped => size.usual,
                _ => neck.map_or(least_of(size), |neck| neck.width).min(full[n]),
            };
            let thin: Vec<Nm> = sizes.iter().enumerate().map(least).collect();
            let on_layers = thin.iter().zip(&full);
            let warm = on_layers
                .map(|(&thin, &full)| neck_length::longest(thin, full, copper))
                .min();
            let longest = neck.map_or(warm.unwrap_or(0), |neck| neck.longest);
            let far = match neck {
                Some(neck) => neck.longest,
                None if is_cramped => longest.max(USUAL_NECK),
                None => USUAL_NECK,
            };
            let narrow = (thin != full || is_cramped).then(|| (all.track(&thin, net, &like, &mut alike.0), far));
            let wide = all.track(&full, net, &like, &mut alike.0);
            let drill = through(world, net, None);
            let via = all.via(world, drill, &like, &mut alike.1);
            let small = smallest
                .filter(|_| is_cramped)
                .map(|size| through(world, net, Some(size)))
                .filter(|small| small.size < drill.size);
            let small_via = small.map(|small| all.via(world, small, &like, &mut alike.1));
            all.of.push(Own {
                net,
                wide,
                narrow,
                longest: (thin != full && freedom < Freedom::AnyLength && longest < Nm::MAX).then_some(longest),
                via,
                small_via,
                via_worth: (grounds.contains(&net) || trunks.has(net)).then_some(GROUND_VIA),
                weight: 1.0,
            });
        }
        // One that may be narrow anywhere has another way out than to push others aside.
        let width = |own: &Own| {
            all.tracks[own.track(own.is_narrow_anywhere())]
                .widths
                .iter()
                .copied()
                .max()
                .unwrap_or(1)
                .max(1)
        };
        let thinnest = all.of.iter().map(width).min().unwrap_or(1) as f32;
        let weights: Vec<f32> = all.of.iter().map(|own| width(own) as f32 / thinnest).collect();
        all.of
            .iter_mut()
            .zip(weights)
            .for_each(|(own, weight)| own.weight = weight);
        all
    }

    /// How near the middles of two tracks of different nets may come anywhere.
    pub fn closest(&self, world: &World, layers: &[LayerId]) -> Nm {
        let pair = |a: &Track, b: &Track| {
            let nets = a
                .nets
                .iter()
                .find_map(|&one| Some((one, *b.nets.iter().find(|&&other| other != one)?)));
            let (one, other) = nets?;
            let on = |(n, &layer): (usize, &LayerId)| {
                let (a, b) = (Tool::Track(a.pen(n, layers, one)), Tool::Track(b.pen(n, layers, other)));
                apart(world, &a, &b, layer)
            };
            layers.iter().enumerate().map(on).min()
        };
        let all = self.tracks.iter().enumerate();
        let pairs = all.flat_map(|(n, a)| self.tracks[n..].iter().filter_map(move |b| pair(a, b)));
        pairs.min().unwrap_or(0)
    }

    fn track(&mut self, widths: &[Nm], net: NetId, like: &Likeness, alike: &mut Vec<Likeness>) -> usize {
        let same = |(track, other): (&Track, &Likeness)| track.widths == widths && other == like;
        let known = self.tracks.iter().zip(alike.iter()).position(same);
        let at = known.unwrap_or_else(|| {
            alike.push(like.clone());
            self.tracks.push(Track {
                widths: widths.to_vec(),
                nets: Vec::new(),
            });
            self.tracks.len() - 1
        });
        self.tracks[at].nets.push(net);
        at
    }

    fn via(&mut self, world: &World, drill: Drill, like: &Likeness, alike: &mut Vec<Likeness>) -> usize {
        let is_same = |other: &Drill| (other.size, other.hole) == (drill.size, drill.hole);
        let same = |(via, other): (&Via, &Likeness)| is_same(&via.drill) && other == like;
        let known = self.vias.iter().zip(alike.iter()).position(same);
        let at = known.unwrap_or_else(|| {
            alike.push(like.clone());
            self.vias.push(Via {
                beside: beside(world, &drill),
                drill,
                nets: Vec::new(),
            });
            self.vias.len() - 1
        });
        self.vias[at].nets.push(drill.net);
        at
    }
}

impl Track {
    /// As it is laid on a layer for one of its nets, if it can be another than `not`.
    pub fn tool(&self, world: &World, layer: usize, layers: &[LayerId], not: NetId) -> Option<Tool> {
        let net = standing_for(world, &[not], &self.nets)?.1;
        Some(Tool::Track(self.pen(layer, layers, net)))
    }

    pub fn pen(&self, layer: usize, layers: &[LayerId], net: NetId) -> Pen {
        Pen {
            net,
            width: self.widths[layer],
            layer: layers[layer],
        }
    }
}

impl Via {
    pub fn tool(&self, world: &World, not: NetId) -> Option<Tool> {
        let net = standing_for(world, &[not], &self.nets)?.1;
        Some(Tool::Via(Drill { net, ..self.drill }))
    }
}

// shortcut: only vias through the whole board, use the other spans of the stack once boards with buried or micro
// vias are to be routed this way
fn through(world: &World, net: NetId, size: Option<(Nm, Nm)>) -> Drill {
    let copper: Vec<LayerId> = world.copper().iter().collect();
    let whole = (
        copper.first().copied().unwrap_or_default(),
        copper.last().copied().unwrap_or_default(),
    );
    drill(world, net, NOWHERE, ViaKind::Through, whole, size)
}

/// The smallest via that a net class of the board has, and its hole. One that no class has may be more than its maker
/// was asked for.
fn smallest_via(world: &World) -> Option<(Nm, Nm)> {
    let mut classes = BTreeSet::new();
    let nets = world.board().nets.iter().enumerate().skip(1);
    let one_of_each = nets.filter(|(_, net)| classes.insert(net.class));
    let sizes = one_of_each.map(|(n, _)| through(world, NetId(n as u32), None));
    sizes.map(|drill| (drill.size, drill.hole)).min()
}

/// Two vias of one net keep their holes apart, and their rings so that no thin neck joins them.
pub(in crate::many) fn beside(world: &World, drill: &Drill) -> Nm {
    let via = drill.via(NOWHERE);
    let asked = world
        .rules()
        .ask(Constraint::HoleToHole, Item::Via(&via), Some(Item::Via(&via)), None);
    (drill.hole + asked.least().max(0)).max(drill.size + BESIDE)
}

/// Without rules of its own a board treats the nets of a class alike. With them each net is asked about.
fn likeness(world: &World, net: NetId, nets: &[NetId], layers: &[LayerId]) -> Likeness {
    let rules = world.rules();
    let class = world.board().nets.get(net.0 as usize).map_or(0, |net| net.class);
    if rules.source().is_empty() {
        return vec![Nm::from(class)];
    }
    let own = layers.iter().flat_map(|&layer| {
        let others = nets.iter().filter(move |&&other| other != net);
        others.map(move |&other| between(world, net, other, layer))
    });
    std::iter::once(Nm::from(class)).chain(own).collect()
}

fn between(world: &World, a: NetId, b: NetId, layer: LayerId) -> Nm {
    let track = |net| Pen { net, width: 1, layer }.leg(NOWHERE, NOWHERE);
    let (a, b) = (track(a), track(b));
    let asked = world.rules().ask(
        Constraint::Clearance,
        Item::Track(&a),
        Some(Item::Track(&b)),
        Some(layer),
    );
    asked.least()
}

/// One of some nets and another one of others, by which the rules are asked for all of them, as what they ask is between
/// two nets. The halves of a differential pair stand for no others, as they may be closer to each other.
pub(in crate::many) fn standing_for(world: &World, nets: &[NetId], others: &[NetId]) -> Option<(NetId, NetId)> {
    let pairs = || nets.iter().flat_map(|&a| others.iter().map(move |&b| (a, b)));
    let is_one_pair = |a, b| world.rules().pair(a).is_some_and(|pair| pair.other == b);
    let strangers = pairs().find(|&(a, b)| a != b && !is_one_pair(a, b));
    strangers.or_else(|| pairs().find(|(a, b)| a != b))
}

/// How far the middles of two brushes have to stay apart on a layer when they are of different nets.
pub(in crate::many) fn apart(world: &World, a: &Tool, b: &Tool, layer: LayerId) -> Nm {
    let laid = |tool: &Tool| match tool {
        Tool::Track(pen) => (Some(pen.leg(NOWHERE, NOWHERE)), None),
        Tool::Via(drill) => (None, Some(drill.via(NOWHERE))),
    };
    let (laid_a, laid_b) = (laid(a), laid(b));
    let Some((first, second)) = item(&laid_a).zip(item(&laid_b)) else {
        return 0;
    };
    let ask = |constraint, a, b| world.rules().ask(constraint, a, Some(b), Some(layer)).least().max(0);
    let mut apart = a.half() + b.half() + ask(Constraint::Clearance, first, second).max(1);
    if let Tool::Via(drill) = a {
        apart = apart.max(half_up(drill.hole) + ask(Constraint::HoleClearance, first, second) + b.half());
    }
    if let Tool::Via(drill) = b {
        apart = apart.max(half_up(drill.hole) + ask(Constraint::HoleClearance, second, first) + a.half());
    }
    if let (Tool::Via(one), Tool::Via(other)) = (a, b) {
        apart = apart.max(half_up(one.hole) + half_up(other.hole) + ask(Constraint::HoleToHole, first, second));
    }
    apart
}

fn item(laid: &(Option<ecad_model::Track>, Option<ecad_model::Via>)) -> Option<Item<'_>> {
    let track = laid.0.as_ref().map(Item::Track);
    track.or_else(|| laid.1.as_ref().map(Item::Via))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::DesignSettings;
    use ecad_rules::Rules;

    use super::*;
    use crate::sketch;

    #[test]
    fn halves_of_a_pair_stand_for_no_others() {
        let mut board = sketch::board(2, 3);
        let nets = Arc::make_mut(&mut board.nets);
        (nets[1].name, nets[2].name) = ("D_P".into(), "D_N".into());
        let rules = Rules::new(&board, &DesignSettings::default(), |_, _, _| Default::default());
        let world = World::new(Arc::new(rules));
        let of = |nets: &[u32], others: &[u32]| {
            let [nets, others] = [nets, others].map(|some| some.iter().copied().map(NetId).collect::<Vec<_>>());
            standing_for(&world, &nets, &others).map(|(a, b)| (a.0, b.0))
        };
        assert_eq!(of(&[1, 2, 3], &[1, 2, 3]), Some((1, 3)));
        assert_eq!(of(&[1, 2], &[1, 2]), Some((1, 2)), "there are no others");
        assert_eq!(of(&[3], &[3]), None);
    }
}
