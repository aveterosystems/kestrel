//! What was chosen for the tracks, vias and pairs that are laid next, and which vias there are to choose from. What is
//! not chosen is as the rules prefer it.

use std::collections::HashMap;

use ecad_model::{NetClass, NetId, Nm, ViaKind, ViaSpan};
use ecad_route::{USUAL_VIA, USUAL_WIDTH};
use ecad_rules::Constraint;
use ecad_sim::odd_hole;
use gpui::Context;

use crate::{editing::amount, editing::boxes::Figure, fanout::spans, workspace::Workspace};

/// The bends that tuning adds are no smaller than this.
const SMALLEST_BEND: Nm = 10_000;

/// Sizes and layers for what is laid next. They hold until the project is closed.
#[derive(Default)]
pub(super) struct Chosen {
    /// A width chosen while a track is on its way is for its net only, and one chosen before for every net.
    pub width: Option<(Option<NetId>, Nm)>,
    /// How wide each half of a pair is, and the gap between them.
    pub pair: (Option<Nm>, Option<Nm>),
    /// How wide the tracks of several nets are, and the gap between them.
    pub bus: (Option<Nm>, Option<Nm>),
    /// The size and hole of vias, placed alone or on the way.
    pub via: Option<(Nm, Nm)>,
    /// The layers that a via placed alone joins. `None` for all of them.
    pub span: Option<ViaSpan>,
}

impl Chosen {
    pub(super) fn width_for(&self, net: NetId) -> Option<Nm> {
        let (only, width) = self.width?;
        only.is_none_or(|only| only == net).then_some(width)
    }
}

impl Workspace {
    /// What a box for what is laid next shows. `None` where it is left to the pointer, or a pair's rules are not known yet.
    pub(crate) fn laying_figure(&self, figure: Figure) -> Option<f64> {
        let (chosen, class) = (&self.routing.chosen, self.class_to_come());
        let is_pair = self.tool == "pair";
        let value = match figure {
            Figure::NextWidth if is_pair => match self.routing.pair() {
                Some(pair) => Some(pair.route.sizes().0),
                None => chosen.pair.0.or(class.and_then(|c| c.pair_width.or(c.track_width))),
            },
            Figure::NextWidth if self.tool == "multi" => match self.routing.bus() {
                Some(bus) => bus.route.width(),
                None => chosen.bus.0,
            },
            Figure::NextGap if self.tool == "multi" => match self.routing.bus() {
                Some(bus) => Some(bus.route.gap()),
                None => chosen.bus.1,
            },
            Figure::NextWidth => match self.routing.track() {
                Some(track) => Some(track.route.width()),
                None => {
                    let by_class = class.and_then(|c| c.track_width);
                    let usual = self
                        .asked_for(Constraint::TrackWidth)
                        .or(by_class)
                        .unwrap_or(USUAL_WIDTH);
                    Some(chosen.width.map_or(usual, |(_, width)| width))
                }
            },
            Figure::NextGap => match self.routing.pair() {
                Some(pair) => Some(pair.route.sizes().1),
                None => chosen.pair.1.or(class.and_then(|c| c.pair_gap)),
            },
            Figure::NextVia => Some(self.via_sizes_to_come().0),
            Figure::NextHole => Some(self.via_sizes_to_come().1),
            Figure::TestPointSize => Some(self.settings.routing.test_point.size),
            Figure::TestPointHole => self.settings.routing.test_point.hole,
            Figure::BendHeight => self.settings.routing.amplitude,
            Figure::BendSpacing => self.settings.routing.spacing,
            _ => None,
        };
        value.map(|value| value as f64)
    }

    /// Takes what was typed in such a box. `None` for every other box. Nothing typed leaves it to the rules again.
    pub(crate) fn set_laying_figure(
        &mut self,
        figure: Figure,
        words: &str,
        cx: &mut Context<Self>,
    ) -> Option<Result<(), &'static str>> {
        if !figure.is_for_laying() {
            return None;
        }
        let value = match amount::length(words, self.unit()) {
            _ if words.is_empty() => None,
            Ok(value) if value > 0 => Some(value),
            Ok(_) => return Some(Err("Must be greater than 0.")),
            Err(why) => return Some(Err(why)),
        };
        let (pair, bus) = (self.routing.chosen.pair, self.routing.chosen.bus);
        match figure {
            Figure::NextWidth if self.tool == "pair" => self.choose_pair(value, pair.1, cx),
            Figure::NextWidth if self.tool == "multi" => self.choose_bus(value, bus.1, cx),
            Figure::NextGap if self.tool == "multi" => self.choose_gap(value, cx),
            Figure::NextWidth => {
                self.set_track_width(value, cx);
                self.say_if_kept(value, cx);
            }
            Figure::NextGap => self.choose_pair(pair.0, value, cx),
            Figure::NextVia | Figure::NextHole => {
                let (size, hole) = self.via_sizes_to_come();
                let is_size = figure == Figure::NextVia;
                let via = value.map(|value| if is_size { (value, hole) } else { (size, value) });
                if via.is_some_and(|(size, hole)| hole >= size) {
                    return Some(Err("The hole must be smaller than the via."));
                }
                self.choose_via(via, cx);
            }
            Figure::TestPointSize | Figure::TestPointHole => {
                if let Err(why) = self.type_test_point(figure, value, cx) {
                    return Some(Err(why));
                }
            }
            _ if value.is_some_and(|value| value < SMALLEST_BEND) => return Some(Err("Too small for a bend.")),
            Figure::BendHeight => self.choose_routing(cx, |choices| choices.amplitude = value),
            _ => self.choose_routing(cx, |choices| choices.spacing = value),
        }
        Some(Ok(()))
    }

    pub(super) fn choose_pair(&mut self, width: Option<Nm>, gap: Option<Nm>, cx: &mut Context<Self>) {
        self.routing.chosen.pair = (width, gap);
        self.change_pair(cx, |route| {
            route.set_sizes(width, gap);
        });
        let now = self.routing.pair().map(|pair| pair.route.sizes());
        if now.is_some_and(|(w, g)| width.is_some_and(|width| width != w) || gap.is_some_and(|gap| gap != g)) {
            self.flash(
                "The size changes on the next layer. Tracks already laid keep theirs.",
                cx,
            );
        }
        cx.notify();
    }

    pub(super) fn choose_via(&mut self, via: Option<(Nm, Nm)>, cx: &mut Context<Self>) {
        self.routing.chosen.via = via;
        self.routing.via = None;
        self.change_track(cx, |route| {
            route.set_via(via);
        });
        self.change_pair(cx, |route| {
            route.set_via(via);
        });
        self.change_bus(cx, |route| {
            route.set_via(via);
        });
        cx.notify();
    }

    pub(super) fn choose_span(&mut self, span: ViaSpan, cx: &mut Context<Self>) {
        self.routing.chosen.span = Some(span).filter(|span| Some(*span) != self.design.board.through_span());
        self.routing.via = None;
        cx.notify();
    }

    /// The size and hole of the next via: those chosen, those of the via under the pointer, or those of the rules.
    fn via_sizes_to_come(&self) -> (Nm, Nm) {
        let shown = match &self.routing.via {
            Some(Ok(placed)) if self.tool == "via" => Some((placed.via.size, placed.via.drill)),
            _ => None,
        };
        let class = self.class_to_come();
        let by_class = (class.and_then(|c| c.via_size), class.and_then(|c| c.via_drill));
        let size = self.asked_for(Constraint::ViaDiameter).or(by_class.0);
        let hole = self.asked_for(Constraint::HoleSize).or(by_class.1);
        let usual = (size.unwrap_or(USUAL_VIA.0), hole.unwrap_or(USUAL_VIA.1));
        self.routing.chosen.via.or(shown).unwrap_or(usual)
    }

    /// What the rules ask of new copper of the net on its way or selected, which may have settings of its own. `None`
    /// without a net, and until the board is ready for the router.
    fn asked_for(&self, constraint: Constraint) -> Option<Nm> {
        let net = self.selected_net().filter(|&net| net != NetId::NONE)?;
        let (_, world) = self.routing.world.as_ref()?;
        world.rules().in_force(net, constraint, None).new_copper()
    }

    /// The class of the net on its way or selected, or else the one that nets are in by themselves.
    fn class_to_come(&self) -> Option<&NetClass> {
        let board = &self.design.board;
        let net = self.selected_net().and_then(|net| board.nets.get(net.0 as usize));
        board.classes.get(net.map_or(0, |net| net.class as usize))
    }

    /// The span and kind of a via that is placed alone.
    pub(super) fn span_to_come(&self) -> Option<(ViaSpan, ViaKind)> {
        let board = &self.design.board;
        let has = |span: &ViaSpan| {
            let layers = [span.layers.0, span.layers.1];
            let is_here = layers.iter().all(|layer| self.design.facts.copper.contains(layer));
            is_here && (board.spans.is_empty() || board.spans.contains(span))
        };
        let span = self.routing.chosen.span.filter(has).or(board.through_span())?;
        Some((span, board.kind_of_span(span)))
    }

    /// The spans that a via placed alone may have: those of the stack, or where that has no list, from the layer being
    /// worked on to every other, and with a laser to those beside it.
    pub(crate) fn spans_to_choose(&self) -> Vec<ViaSpan> {
        let board = &self.design.board;
        let mut all = spans(board);
        if !board.spans.is_empty() {
            return all;
        }
        let (copper, from) = (&self.design.facts.copper, self.active_layer());
        let to = |layer, is_micro| ViaSpan {
            layers: (from.min(layer), from.max(layer)),
            is_micro,
        };
        let others = copper
            .iter()
            .filter(|&&layer| layer != from)
            .map(|&layer| to(layer, false));
        all.extend(others.filter(|span| Some(*span) != board.through_span()));
        let at = copper.iter().position(|&layer| layer == from).unwrap_or(0);
        let beside = [at.checked_sub(1), Some(at + 1)].into_iter().flatten();
        all.extend(beside.filter_map(|at| copper.get(at)).map(|&layer| to(layer, true)));
        all
    }

    /// The sizes that vias and tracks of the board have, the most used first.
    pub(super) fn sizes_in_use(&self) -> (Vec<(Nm, Nm)>, Vec<Nm>) {
        let board = &self.design.board;
        let vias = board
            .vias
            .iter()
            .filter(|via| !odd_hole(via))
            .map(|via| (via.size, via.drill));
        (most_used(vias), most_used(board.tracks.iter().map(|track| track.width)))
    }

    /// Says so when the rules allow another width only.
    fn say_if_kept(&mut self, wanted: Option<Nm>, cx: &mut Context<Self>) {
        let now = self.routing.track().map(|track| track.route.width());
        if let (Some(wanted), Some(width)) = (wanted, now)
            && width != wanted
        {
            let limit = self.unit().full(width as f64, 3);
            let words = if width > wanted { "at least" } else { "at most" };
            self.flash(format!("The rules require {words} {limit} here."), cx);
        }
    }
}

/// Each once, the most common first.
fn most_used<T: Copy + Ord + std::hash::Hash>(all: impl Iterator<Item = T>) -> Vec<T> {
    let mut counts: HashMap<T, usize> = HashMap::new();
    all.for_each(|one| *counts.entry(one).or_default() += 1);
    let mut all: Vec<_> = counts.into_iter().collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    all.into_iter().map(|(one, _)| one).collect()
}
