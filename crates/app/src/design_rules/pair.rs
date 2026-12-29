//! The two objects whose rules are looked at: picking them on the board, and the gap between them.

use std::sync::Arc;

use ecad_edit::Change;
use ecad_model::LayerId;
use ecad_render::{Item, Mark, Tone};
use ecad_rules::{ItemId, Rules, Trail, Unruled};
use gpui::{AppContext, Context, Task};

use super::RulesTab;
use crate::{
    checks::{Gap, Set, capital, gap_of_two},
    routing::drawn,
    workspace::{Selection, Workspace, drawn as on_drawing},
};

#[derive(Default)]
pub(super) struct Pair {
    /// None, one or two.
    pub items: Vec<ItemId>,
    pub found: Option<Found>,
    /// What it is being worked out for, or was.
    asked: Option<(Arc<Rules>, LayerId)>,
    _working: Option<Task<()>>,
}

/// What there is to say of two objects.
pub(super) struct Found {
    pub trail: Result<Trail, Unruled>,
    /// How far apart they are, in nanometres. `None` when they are nowhere beside each other.
    pub distance: Option<f64>,
    gap: Option<Gap>,
    /// Who asks for the gap that holds.
    who: String,
}

impl Found {
    pub fn is_too_close(&self) -> bool {
        // Both are worked out in fractions.
        const SLACK: f64 = 1.;
        let least = self.trail.as_ref().map_or(0, |trail| trail.least);
        self.distance.is_some_and(|distance| distance + SLACK < least as f64)
    }
}

impl Pair {
    fn of(items: Vec<ItemId>) -> Self {
        Self {
            items,
            ..Self::default()
        }
    }
}

impl Workspace {
    /// Whether a click on the board picks one of the two.
    pub(crate) fn picks_for_rules(&self) -> bool {
        self.shows_rules(RulesTab::Applies) && self.tool == "select" && self.editing.carried.is_none()
    }

    /// Takes an object as the next of the two. After two it begins again, and nothing takes both away.
    pub(crate) fn pick_for_rules(&mut self, thing: Option<Item>, cx: &mut Context<Self>) {
        self.select(Selection::Nothing, false, cx);
        let mut items = std::mem::take(&mut self.design_rules.pair).items;
        match thing.map(id_of) {
            None => items.clear(),
            Some(id) if items.len() == 1 && items[0] != id => items.push(id),
            Some(id) => items = vec![id],
        }
        self.design_rules.pair = Pair::of(items);
        cx.notify();
    }

    /// Begins with the two things that a finding is about, or that are selected.
    pub(super) fn pick_what_is_looked_at(&mut self, cx: &mut Context<Self>) {
        let of_finding = self.chosen_finding().filter(|(chosen, finding)| {
            chosen.set == Set::Board && finding.items.len() == 2 && !self.is_out_of_date(Set::Board)
        });
        let items = match of_finding {
            Some((_, finding)) => finding.items.clone(),
            None => {
                let selected = self.selection.things().into_iter();
                selected.map(|item| id_of(on_drawing(item))).collect()
            }
        };
        if items.len() == 2 {
            self.design_rules.pair = Pair::of(items);
            self.select(Selection::Nothing, true, cx);
        }
    }

    /// Works out what holds between the two, unless that is known or on its way.
    pub(super) fn measure_pair(&mut self, rules: &Arc<Rules>, cx: &mut Context<Self>) {
        let copper = &self.design.facts.copper;
        let active = copper.get(self.board_shows.layer).copied().unwrap_or(LayerId(0));
        let pair = &mut self.design_rules.pair;
        let asked = pair.asked.as_ref();
        if asked.is_some_and(|(of, layer)| Arc::ptr_eq(of, rules) && *layer == active) {
            return;
        }
        let [a, b] = pair.items[..] else { return };
        let on = rules.clone();
        let work = cx.background_spawn(async move { found(&on, [a, b], active) });
        pair.asked = Some((rules.clone(), active));
        pair._working = Some(cx.spawn(async move |this, cx| {
            let found = work.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                this.design_rules.pair.found = found;
                cx.notify();
            });
        }));
    }

    /// The two may have other numbers once things came or went.
    pub(crate) fn pair_follows(&mut self, change: &Change) {
        if change.relayered || !change.added.is_empty() || !change.removed.is_empty() {
            self.design_rules.pair = Pair::default();
        }
    }

    /// The two, to outline on the board.
    pub(crate) fn pair_for_rules(&self) -> impl Iterator<Item = Item> {
        let items = self.design_rules.pair.items.iter();
        items.filter(|_| self.picks_for_rules()).map(|id| drawn(*id))
    }

    fn pair_found(&self) -> Option<&Found> {
        self.design_rules.pair.found.as_ref().filter(|_| self.picks_for_rules())
    }

    pub(crate) fn pair_mark(&self) -> Option<Mark> {
        let found = self.pair_found()?;
        let gap = found.gap?;
        let tone = if found.is_too_close() { Tone::Error } else { Tone::Gold };
        Some(Mark::Gap(gap.from, gap.to, tone))
    }

    /// The gap between the two, what to say beside it, and whether it is too small.
    pub(crate) fn pair_note(&self) -> Option<(Gap, Vec<String>, bool)> {
        let found = self.pair_found()?;
        let trail = found.trail.as_ref().ok()?;
        let show = |length: f64| self.unit().full(length, 3);
        let words = vec![
            show(found.distance?),
            format!("{}: {}", found.who, show(trail.least as f64)),
        ];
        Some((found.gap?, words, found.is_too_close()))
    }
}

/// `None` when the board no longer has one of them.
fn found(rules: &Rules, items: [ItemId; 2], active: LayerId) -> Option<Found> {
    let [a, b] = [items[0].find(rules.board())?, items[1].find(rules.board())?];
    let trail = rules.trail(a, b, Some(active));
    let layer = trail.as_ref().ok().and_then(|trail| trail.layer);
    let apart = trail.is_ok().then(|| gap_of_two([a, b], layer, rules)).flatten();
    let holds = trail.as_ref().ok().and_then(|trail| trail.steps.get(trail.holds));
    Some(Found {
        who: holds.map_or(String::new(), |step| capital(&rules.explain(step.from))),
        trail,
        distance: apart.map(|(distance, _)| distance),
        gap: apart.and_then(|(_, gap)| gap),
    })
}

/// Where something that is drawn is in the lists of the board.
fn id_of(item: Item) -> ItemId {
    match item {
        Item::Track(n) => ItemId::Track(n),
        Item::Via(n) => ItemId::Via(n),
        Item::Zone(n) => ItemId::Zone(n),
        Item::Shape(n) => ItemId::Shape(n),
        Item::Text(n) => ItemId::Text(n),
        Item::Footprint(n) => ItemId::Footprint(n),
        Item::Pad(part, n) => ItemId::Pad(part, n),
        Item::PartZone(part, n) => ItemId::FootprintZone(part, n),
        Item::Property(part, n) => ItemId::PropertyText(part, n),
        Item::PartText(part, n) => ItemId::FootprintText(part, n),
    }
}
