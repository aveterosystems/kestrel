//! How far the two halves of a pair are held apart off the pads they start or end on, as the pads are, when they
//! cannot come together at the pair's gap sooner: the gateways of KiCad's `pns_diff_pair.cpp`, in a few sizes.

use ecad_model::Point;

use super::PairRoute;
use super::halves::halves;
use super::head::middle_of;

/// How much further, in pitches, the halves are held apart off the pads they start or end on each time they cannot
/// come together sooner.
const START_STEP: f64 = 1.0;
const END_STEP: f64 = 0.5;
/// The most, in pitches, they are held apart at both ends together.
const MOST_HELD: f64 = 12.0;
/// How many holds are searched for one move of the pointer, beyond the usual one.
const SEARCHES: usize = 6;

impl PairRoute {
    /// The holds to try after the usual one, the shortest first, within what the rules let a pair run apart. Only
    /// those whose leads off the pads are clear by themselves are worth a search. None at one end may still go where
    /// the way goes straight on there, but comes last if its lead isn't clear.
    pub(super) fn holds(&mut self, pointer: Point, pads: Option<[Point; 2]>) -> Vec<[f64; 2]> {
        let pitch = (self.width + self.gap) as f64;
        let most = self.uncoupled_limit().unwrap_or(f64::INFINITY).min(MOST_HELD * pitch);
        let start = self.run.middle.end().unwrap_or(pointer);
        let goal = pads.map_or_else(|| self.options.grid.nearest(pointer), middle_of);
        let steps = |step: f64| {
            (0..)
                .map(move |n| n as f64 * step * pitch)
                .take_while(move |&h| h <= most)
        };
        let mut last = [false; 2];
        let starts: Vec<f64> = match self.run.middle.points().len() == 1 {
            true => {
                let from = self.run.from;
                last[0] = !self.leads_clear(from, start, goal, 0.0);
                steps(START_STEP)
                    .filter(|&h| h == 0.0 || self.leads_clear(from, start, goal, h))
                    .collect()
            }
            false => vec![self.run.hold],
        };
        let ends: Vec<f64> = match pads {
            Some(pads) => {
                last[1] = !self.leads_clear(pads, goal, start, 0.0);
                steps(END_STEP)
                    .filter(|&h| h == 0.0 || self.leads_clear(pads, goal, start, h))
                    .collect()
            }
            None => vec![0.0],
        };
        let mut holds: Vec<[f64; 2]> = starts
            .iter()
            .flat_map(|&s| ends.iter().map(move |&e| [s, e]))
            .filter(|&[s, e]| s + e > self.run.hold && s + e <= most)
            .collect();
        let unlikely = |hold: &[f64; 2]| (0..2).filter(|&n| last[n] && hold[n] == 0.0).count();
        holds.sort_by(|a, b| {
            let shorter = (a[0] + a[1]).total_cmp(&(b[0] + b[1]));
            unlikely(a).cmp(&unlikely(b)).then(shorter)
        });
        holds.truncate(SEARCHES);
        holds
    }

    /// Whether both halves can go straight out from two pads, `hold` apart as they are, and in to the pitch.
    fn leads_clear(&mut self, pads: [Point; 2], between: Point, toward: Point, hold: f64) -> bool {
        let out = self.straight_out(pads, between, toward, hold);
        let pitch = (self.width + self.gap) as f64;
        let leads = halves(&[between, out], pads, None, pitch, [hold, 0.0]);
        let rooms = self.rooms.iter_mut();
        leads
            .iter()
            .zip(rooms)
            .all(|(lead, room)| lead.windows(2).all(|leg| room.is_clear(leg[0], leg[1])))
    }

    /// The longest the rules let the two halves run apart, if they say.
    fn uncoupled_limit(&self) -> Option<f64> {
        let track = |net| ecad_model::Track {
            shape: ecad_model::TrackShape::Line {
                start: self.run.from[0],
                end: self.run.from[0],
            },
            width: self.width,
            layer: self.run.layer,
            net,
            locked: false,
            src: None,
        };
        let first = track(self.nets[0]);
        let asked = self.world.rules().ask(
            ecad_rules::Constraint::PairUncoupled,
            ecad_rules::Item::Track(&first),
            None,
            Some(self.run.layer),
        );
        asked.max.map(|max| max as f64)
    }
}
