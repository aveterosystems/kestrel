//! Following a line and looking closely at one place of it, away from the interface thread.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError, atomic::Ordering},
};

use ecad_model::{Board, LayerId, NetId, Nm};
use ecad_sim::{
    Control, Failure,
    impedance::{AlongNet, Answer, Cross, Follower, Made, Mode, Piece, Stackup, Tolerances, solve, spread},
    signals::route::{NoRoute, Route},
};
use rayon::prelude::*;

use crate::simulate::signals::{
    Signal,
    judge::{length, ohms},
};

/// The solver for one board. It keeps every cross-section it has solved.
pub(super) type Bench = Arc<Mutex<Option<Follower>>>;

/// What is known of a line once it has been followed.
pub(in crate::simulate) struct Followed {
    pub signal: Signal,
    /// The line's net, and then its partner for a pair.
    pub along: Vec<(NetId, AlongNet)>,
    /// How the line carries a signal, for each layer and width it has.
    pub modes: HashMap<(LayerId, Nm), Mode>,
    /// The way of an edge down its copper. `None` for a pair, whose halves would have to be followed together.
    pub route: Option<Result<Arc<Route>, NoRoute>>,
}

/// A cut across the line at one place.
pub(in crate::simulate) struct Look {
    pub net: NetId,
    pub piece: Piece,
    pub cross: Option<Cross>,
    /// With every neighbour in it.
    pub answer: Option<Answer>,
    /// The line's own tracks over boards as made, with the loss at the frequency set when it was worked out.
    pub made: Option<Made>,
}

/// Nanometres of a line, seconds from end to end, and decibels lost on the way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::simulate) struct Travel {
    pub length: f64,
    pub delay: f64,
    pub loss: f64,
    /// Nanometres that no delay or loss is known for.
    pub unknown: f64,
}

impl Travel {
    /// Seconds from end to end, if any of it is known.
    pub(in crate::simulate) fn known_delay(&self) -> Option<f64> {
        (self.length > self.unknown).then_some(self.delay)
    }

    /// Decibels in all and in each 100 mm, if any of it is known.
    pub(in crate::simulate) fn known_loss(&self) -> Option<[f64; 2]> {
        let known = self.length - self.unknown;
        (known > 0.).then(|| [self.loss, self.loss / known * 1e8])
    }

    /// How much longer this one is than the other, and later if all of both is known.
    pub(in crate::simulate) fn apart(&self, other: &Self) -> (f64, Option<f64>) {
        let whole = self.unknown + other.unknown == 0.;
        let later = whole.then(|| (self.delay - other.delay).abs());
        ((self.length - other.length).abs(), later)
    }
}

impl Followed {
    /// Seconds along one piece. The slowest of the line's other tracks answers for a kind that was not solved.
    pub(in crate::simulate) fn delay(&self, piece: &Piece) -> f64 {
        // Far above the frequencies at which the resistance of the copper slows a wave down.
        let of = |mode: &Mode| mode.at(1e9).delay * length(piece) * 1e-9;
        match self.modes.get(&(piece.layer, piece.width)) {
            Some(mode) => of(mode),
            None => self.modes.values().map(of).fold(0., f64::max),
        }
    }

    /// Down one net of the line, at one frequency.
    pub(in crate::simulate) fn travel(&self, net: NetId, hertz: f64) -> Travel {
        let pieces = self.along.iter().filter(|a| a.0 == net).flat_map(|a| &a.1.pieces);
        let mut lengths: HashMap<(LayerId, Nm), f64> = HashMap::new();
        for p in pieces {
            *lengths.entry((p.layer, p.width)).or_default() += length(p);
        }
        let mut out = Travel::default();
        for (key, length) in lengths {
            out.length += length;
            match self.modes.get(&key).map(|m| m.at(hertz)) {
                Some(wave) => {
                    out.delay += wave.delay * length * 1e-9;
                    out.loss += wave.loss * length * 1e-9;
                }
                None => out.unknown += length,
            }
        }
        out
    }

    /// The longest piece that is much like most of the line, which is a good place to look at first.
    pub(in crate::simulate) fn typical(&self, usual: Option<f64>) -> Option<Piece> {
        let pair = self.signal.partner.is_some();
        let like = |p: &Piece| {
            let ohms = ohms(p, pair).zip(usual);
            (
                ohms.is_some_and(|(z, usual)| (z / usual - 1.).abs() < 0.03),
                length(p) as i64,
            )
        };
        self.along.first()?.1.pieces.iter().max_by_key(|p| like(p)).copied()
    }
}

/// Hands the board's solver to some work, making it first if this is the first question.
fn at_bench<T>(
    bench: &Bench,
    board: &Board,
    work: impl FnOnce(&mut Follower) -> Result<T, Failure>,
) -> Result<T, Failure> {
    // What was solved is only ever added to, so it is still good after a panic.
    let mut bench = bench.lock().unwrap_or_else(PoisonError::into_inner);
    if bench.is_none() {
        *bench = Some(Follower::new(Stackup::new(board).map_err(Failure::Problems)?));
    }
    bench.as_mut().map_or(Err(Failure::NotSolved), work)
}

pub(super) fn follow(board: &Board, signal: Signal, bench: &Bench, control: &Control) -> Result<Followed, Failure> {
    at_bench(bench, board, |follower| {
        let mut along = vec![(
            signal.net,
            follower.along_net(board, signal.net, signal.partner, control)?,
        )];
        if let Some(partner) = signal.partner {
            let other = follower.along_net(board, partner, Some(signal.net), control)?;
            along.push((partner, other));
        }
        if let Some(tell) = control.progress {
            tell("Calculating delay and loss");
        }
        let stack = Stackup::new(board).map_err(Failure::Problems)?;
        let modes = modes(board, &stack, signal, &along, follower, control);
        if stopped(control) {
            return Err(Failure::Stopped);
        }
        let is_single = signal.partner.is_none();
        let route = is_single.then(|| Route::new(board, &stack, signal.net, &along[0].1).map(Arc::new));
        Ok(Followed {
            signal,
            along,
            modes,
            route,
        })
    })
}

fn stopped(control: &Control) -> bool {
    control.stop.is_some_and(|s| s.load(Ordering::Relaxed))
}

/// Solves the longest piece of each layer and width in full, with the line's own tracks alone.
fn modes(
    board: &Board,
    stack: &Stackup,
    signal: Signal,
    along: &[(NetId, AlongNet)],
    follower: &Follower,
    control: &Control,
) -> HashMap<(LayerId, Nm), Mode> {
    let mut out = HashMap::new();
    for (net, along) in along {
        let mut longest: HashMap<(LayerId, Nm), Piece> = HashMap::new();
        for p in along.pieces.iter().filter(|p| p.impedance.is_some()) {
            // Beside its partner comes before long.
            let rank = |p: &Piece| (p.differential.is_some(), length(p) as i64);
            let best = longest.entry((p.layer, p.width)).or_insert(*p);
            if rank(p) > rank(best) {
                *best = *p;
            }
        }
        longest.retain(|key, _| !out.contains_key(key));
        let (keys, pieces): (Vec<_>, Vec<_>) = longest.into_iter().unzip();
        let partner = signal.nets().find(|n| n != net);
        let cuts = follower.cross_sections(board, partner, &pieces);
        let solved = keys.into_par_iter().zip(cuts).filter_map(|(key, cross)| {
            let cross = cross.filter(|_| !stopped(control))?;
            let mut section = cross.section;
            section.tracks.truncate(1 + usize::from(cross.has_partner));
            Some((key, solve(stack, &section).ok()?.main().clone()))
        });
        let solved: Vec<_> = solved.collect();
        out.extend(solved);
    }
    out
}

pub(super) fn look(
    board: &Board,
    (signal, net, piece): (Signal, NetId, Piece),
    hertz: f64,
    bench: &Bench,
) -> Result<Look, Failure> {
    let partner = signal.nets().find(|n| *n != net);
    let cross = at_bench(bench, board, |follower| {
        Ok(follower.cross_sections(board, partner, &[piece]).pop().flatten())
    })?;
    let stack = Stackup::new(board).map_err(Failure::Problems)?;
    let answer = cross.as_ref().and_then(|c| solve(&stack, &c.section).ok());
    let made = cross.as_ref().and_then(|c| {
        let mut own = c.section.clone();
        own.tracks.truncate(1 + usize::from(c.has_partner));
        spread(&stack, &own, &Tolerances::default(), hertz).ok()
    });
    Ok(Look {
        net,
        piece,
        cross,
        answer,
        made,
    })
}
