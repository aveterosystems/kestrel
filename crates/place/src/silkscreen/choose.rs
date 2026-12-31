//! Picks a place for each name by simulated annealing, with the schedule of Christensen, Marks and Shieber: it starts
//! where one more conflict is undone two times in three, looks at 20 names for each there is, or until 5 for each have
//! moved, cools by a tenth, and ends after 50 rounds or when nothing moves any more. Their names begin at random; these
//! begin at the best place each has by itself, which they found to make no difference.

use ecad_check::drc::Silkscreen;
use ecad_model::Nm;
use ecad_rules::Item;

use crate::search::dice::Dice;

use super::label::Label;

const ROUNDS: usize = 50;
const LOOKS: usize = 20;
const MOVES: usize = 5;
const COOLING: f64 = 0.9;

/// Two names next to each other are read as one, so they are kept this far apart where there is room.
const APART: Nm = 300_000;
/// The same with a caption, which has spaces between its own words.
const APART_FROM_CAPTION: Nm = 1_000_000;
/// What it costs when they aren't, as a share of a conflict.
const TOGETHER: f64 = 0.1;
const TOGETHER_WITH_CAPTION: f64 = 0.25;
/// What a conflict of two names costs, as each is a finding.
const CONFLICT: f64 = 1.0;
/// With a caption it costs more than to leave that out, so none is ever in conflict.
const WITH_CAPTION: f64 = 12.0;
/// How much better it has to get before texts that are all right where they are get moved: half a finding.
const WORTH_IT: f64 = 0.5;

pub(super) struct Chooser<'a> {
    silkscreen: &'a Silkscreen<'a>,
    labels: &'a [Label<'a>],
    /// The names that could get in the way of each.
    near: Vec<Vec<usize>>,
}

impl<'a> Chooser<'a> {
    pub fn new(silkscreen: &'a Silkscreen, labels: &'a [Label]) -> Self {
        let reaches: Vec<_> = labels
            .iter()
            .map(|label| {
                let all = label.spots.iter().map(|spot| spot.bounds);
                all.fold(ecad_model::Rect::EMPTY, ecad_model::Rect::union)
                    .grown(APART_FROM_CAPTION)
            })
            .collect();
        let near = |a: usize| {
            let others = (0..labels.len()).filter(|&b| a != b && reaches[a].intersects(&reaches[b]));
            others.collect()
        };
        Self {
            near: (0..labels.len()).map(near).collect(),
            silkscreen,
            labels,
        }
    }

    /// The number of a spot for each name. `None` when it was stopped.
    pub fn choose(&self, goes_on: &dyn Fn() -> bool) -> Option<Vec<usize>> {
        let count = self.labels.len();
        let mut chosen: Vec<usize> = (0..count)
            .map(|name| self.best(name, |spot| self.labels[name].spots[spot].cost))
            .collect();
        let mut dice = Dice::new(1, count as u64);
        let mut heat = 1.0 / 3f64.ln();
        for _ in 0..ROUNDS {
            let mut moves = 0;
            for look in 0..LOOKS * count {
                if look % 1000 == 0 && !goes_on() {
                    return None;
                }
                let name = dice.below(count);
                let spot = dice.below(self.labels[name].spots.len());
                let cost = |spot| self.cost(&chosen, name, spot, Self::boxes_meet);
                let worse = cost(spot) - cost(chosen[name]);
                if spot != chosen[name] && (worse <= 0.0 || dice.unit() < (-worse / heat).exp()) {
                    chosen[name] = spot;
                    moves += 1;
                    if moves > MOVES * count {
                        break;
                    }
                }
            }
            if moves == 0 {
                break;
            }
            heat *= COOLING;
        }
        self.settle(&mut chosen, |_| true);
        // Chance swaps texts that are as good either way round, so what little has to move from where all is now can
        // come out as well.
        let before: Vec<usize> = self.labels.iter().map(|label| label.now).collect();
        let mut now = before.clone();
        self.settle(&mut now, |_| true);
        let worth = if now == before { WORTH_IT } else { 0.0 };
        Some(if self.cost_of_all(&now) <= self.cost_of_all(&chosen) + worth {
            now
        } else {
            chosen
        })
    }

    fn cost_of_all(&self, chosen: &[usize]) -> f64 {
        let each = (0..chosen.len()).map(|name| {
            let alone = self.labels[name].spots[chosen[name]].cost;
            // What two cost each other is in the cost of both.
            (alone + self.cost(chosen, name, chosen[name], Self::meet)) / 2.0
        });
        each.sum()
    }

    /// Gives each that `can_move` the best place there is with the others as they are, until none has a better one.
    pub fn settle(&self, chosen: &mut [usize], can_move: impl Fn(usize) -> bool) {
        // Each move makes the whole better, so this ends. The bound is for rounding alone.
        for _ in 0..100 {
            let mut has_moved = false;
            for name in (0..chosen.len()).filter(|&name| can_move(name)) {
                let spots = &self.labels[name].spots;
                let now = self.cost(chosen, name, chosen[name], Self::meet) - 1e-9;
                // The others only add to what a spot costs by itself.
                let cost = |spot: usize| match spots[spot].cost < now {
                    true => self.cost(chosen, name, spot, Self::meet),
                    false => f64::INFINITY,
                };
                let best = self.best(name, cost);
                if cost(best) < now {
                    chosen[name] = best;
                    has_moved = true;
                }
            }
            if !has_moved {
                return;
            }
        }
    }

    fn best(&self, name: usize, cost: impl Fn(usize) -> f64) -> usize {
        let spots = (0..self.labels[name].spots.len()).map(|spot| (cost(spot), spot));
        spots.min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |(_, spot)| spot)
    }

    fn cost(&self, chosen: &[usize], name: usize, spot: usize, meet: Meet<Self>) -> f64 {
        let others = self.near[name]
            .iter()
            .map(|&other| match meet(self, (name, spot), (other, chosen[other])) {
                Meeting::Apart => 0.0,
                Meeting::Together if self.are_names(name, other) => TOGETHER,
                Meeting::Together => TOGETHER_WITH_CAPTION,
                Meeting::Conflict if self.are_names(name, other) => CONFLICT,
                Meeting::Conflict => WITH_CAPTION,
            });
        self.labels[name].spots[spot].cost + others.sum::<f64>()
    }

    fn are_names(&self, one: usize, other: usize) -> bool {
        self.labels[one].is_name() && self.labels[other].is_name()
    }

    /// How many findings there are about one name.
    pub fn findings_of(&self, chosen: &[usize], name: usize) -> usize {
        self.labels[name].spots[chosen[name]].findings + self.conflicts(chosen, name)
    }

    /// How many findings there are about all names. One about two of them counts once.
    pub fn findings(&self, chosen: &[usize]) -> usize {
        let names = 0..self.labels.len();
        let each = names.clone().map(|name| self.labels[name].spots[chosen[name]].findings);
        each.sum::<usize>() + names.map(|name| self.conflicts(chosen, name)).sum::<usize>() / 2
    }

    fn conflicts(&self, chosen: &[usize], name: usize) -> usize {
        let meet = |other: &usize| self.meet((name, chosen[name]), (*other, chosen[*other]));
        let meetings = self.near[name].iter().map(meet);
        meetings.filter(|meeting| matches!(meeting, Meeting::Conflict)).count()
    }

    /// How two names meet by their letters, as the checks see it.
    fn meet(&self, first: Chosen, second: Chosen) -> Meeting {
        let boxes = self.boxes_meet(first, second);
        if !matches!(boxes, Meeting::Conflict) {
            return boxes;
        }
        let (a, b) = (&self.labels[first.0], &self.labels[second.0]);
        let (one, other) = (&a.spots[first.1], &b.spots[second.1]);
        let (Some(text), Some(with)) = (a.text(one), b.text(other)) else {
            return Meeting::Apart;
        };
        let first = (Item::Text(&text, a.footprint), &a.outline(one));
        let second = (Item::Text(&with, b.footprint), &b.outline(other));
        if self.silkscreen.is_too_near(text.layer, first, second) {
            Meeting::Conflict
        } else {
            Meeting::Together
        }
    }

    /// How they meet by the boxes round them, which is far quicker and hardly differs for names that are upright.
    fn boxes_meet(&self, (a, spot): Chosen, (b, other): Chosen) -> Meeting {
        let apart = if self.are_names(a, b) {
            APART
        } else {
            APART_FROM_CAPTION
        };
        let (a, b) = (&self.labels[a], &self.labels[b]);
        let (first, second) = (&a.spots[spot], &b.spots[other]);
        let (one, other) = (&first.bounds, &second.bounds);
        if a.looks[first.look].layer != b.looks[second.look].layer {
            Meeting::Apart
        } else if one.grown(self.silkscreen.reach()).intersects(other) {
            Meeting::Conflict
        } else if one.grown(apart).intersects(other) {
            Meeting::Together
        } else {
            Meeting::Apart
        }
    }
}

/// The number of a name and of a spot it has.
type Chosen = (usize, usize);
/// How two names at spots of theirs meet.
type Meet<C> = fn(&C, Chosen, Chosen) -> Meeting;

enum Meeting {
    Apart,
    Together,
    Conflict,
}
