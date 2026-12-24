//! Everything a solve asks of the board, gathered and checked before any mesh exists.

use ecad_model::{Board, NetId};

use super::Spot;
use super::contacts::{Contact, contacts};
use super::network::Ends;
use crate::Problem;
use crate::setup::{Pins, Setup};
use crate::stack::{Stack, odd_holes, unfilled};

/// What a solve is for.
pub(crate) enum Job<'a> {
    Setup,
    /// One amp from one spot to another, and nothing else.
    Between(&'a Spot, &'a Spot),
}

/// The pads and places that a solve needs, and which source or load each belongs to.
pub(super) struct PinSet {
    pub contacts: Vec<Contact>,
    pub sources: Vec<Ends>,
    pub loads: Vec<Ends>,
}

impl PinSet {
    /// Also gives the nets they are on, sorted. Everything wrong with the setup, or with those nets,
    /// comes back at once.
    pub(super) fn new(
        board: &Board,
        stack: &Stack,
        setup: &Setup,
        job: &Job,
    ) -> Result<(Self, Vec<NetId>), Vec<Problem>> {
        let mut problems: Vec<Problem> = setup.mistakes().into_iter().map(Problem::new).collect();
        let mut set = Self {
            contacts: vec![],
            sources: vec![],
            loads: vec![],
        };
        let mut take = |spot: &Spot| match contacts(board, stack, spot) {
            Ok(found) => {
                let from = set.contacts.len();
                set.contacts.extend(found);
                (from..set.contacts.len()).collect()
            }
            Err(p) => {
                problems.extend(p);
                Vec::new()
            }
        };
        match job {
            Job::Setup => {
                let mut ends = |from: &Pins, to: &Option<Pins>| Ends {
                    from: take(&Spot::Pins(from.clone())),
                    to: to.as_ref().map_or(vec![], |t| take(&Spot::Pins(t.clone()))),
                    joined: None,
                };
                set.sources.extend(setup.sources.iter().map(|s| ends(&s.from, &s.to)));
                set.loads.extend(setup.loads.iter().map(|l| ends(&l.from, &l.to)));
                if setup.sources.is_empty() {
                    problems.push(Problem::new(
                        "There is no source. Say which pins supply the net, then run again.",
                    ));
                }
            }
            Job::Between(a, b) => set.loads.push(Ends {
                from: take(a),
                to: take(b),
                joined: None,
            }),
        }
        let mut nets: Vec<NetId> = set.contacts.iter().map(|c| c.net).collect();
        nets.sort_unstable();
        nets.dedup();
        for &n in &nets {
            problems.extend(unfilled(board, Some(n)));
            problems.extend(odd_holes(board, Some(n)));
        }
        if problems.is_empty() {
            Ok((set, nets))
        } else {
            Err(problems)
        }
    }
}
