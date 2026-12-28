//! Places the texts on the silkscreen, so that a board can be read: clear of openings in the solder mask, holes, the edge
//! of the board, other silkscreen and each other. There are two sorts. Names are the references of parts, which stand
//! next to them. Captions say what a part, its pins or the whole board are for. They get the better places, and a name
//! that has none left can go. `docs/SILKSCREEN.md` has the rules and where they are from.
//!
//! The method is that of J. Christensen, J. Marks and S. Shieber, "An empirical study of algorithms for point-feature
//! label placement", ACM Transactions on Graphics 14(3), 1995: each text has a set of places round its part, some
//! better than others, and simulated annealing picks one for each so that as few as possible are in conflict. What a
//! conflict is comes from the design rule checks, through [`Silkscreen`].
//!
//! - `body`: the room a part takes up on the board
//! - `label`: a text to place, the ways it can look and the places it can have
//! - `name`: how names look, and which can go
//! - `caption` and `row`: how captions look, and those in a line along a connector
//! - `spots`: where round a part and over a board a text can go
//! - `cost`: how good a place is by itself
//! - `choose`: the annealing

mod body;
mod caption;
mod choose;
mod cost;
mod label;
mod name;
mod row;
mod spots;

use ecad_check::drc::Silkscreen;
use ecad_edit::{Groups, Item, NamePlace, name_of_part};
use ecad_model::{Board, LayerKind, Text};
use ecad_rules::{ItemId, Rules};
use rayon::prelude::*;

use body::Body;
use choose::Chooser;
use cost::{MOVED, Surroundings};
use label::{Label, What};

pub use caption::{Caption, Says};

/// What came of placing names and captions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Names {
    /// The names that get another place. The others are best where they are.
    pub places: Vec<NamePlace>,
    /// The parts whose names are best hidden: small ones without a clear place, and those where nothing is fitted.
    pub hidden: Vec<u32>,
    /// The parts whose names have no clear place. They got the best there is.
    pub unclear: Vec<u32>,
    /// The parts that were asked for by name and whose names are locked themselves.
    pub locked: Vec<u32>,
    /// How many names there were to place.
    pub looked_at: usize,
    /// How many findings the checks have about these names, before and after.
    pub findings: (usize, usize),
    /// The texts of each caption, in the order they were given. None where there is no room or the part is beside the
    /// board.
    pub captions: Vec<Vec<Text>>,
    /// The captions without room, by their places in the list.
    pub no_room: Vec<usize>,
}

/// The captions to place.
#[derive(Clone, Copy, Default)]
pub struct Captions<'a> {
    pub all: &'a [Caption],
    /// Texts of the board that go away for them, by their places in its list.
    pub replaced: &'a [u32],
}

/// Finds places for the names of some parts, or of all that aren't locked, and for captions. Names that are hidden or on
/// another layer stay as they are, and so do those of parts beside the board. Names go only when all were asked for.
/// The same board gives the same places, and there are never more findings than before. `None` when `goes_on` said to
/// stop.
pub fn place_names(
    rules: &Rules,
    which: Option<&[u32]>,
    captions: Captions,
    goes_on: &(dyn Fn() -> bool + Sync),
) -> Option<Names> {
    let board = rules.board();
    let silkscreen = Silkscreen::new(rules);
    let mut bodies: Vec<Body> = board.footprints.iter().map(|f| Body::of(board, f)).collect();
    let captioned = captions.all.iter().filter_map(|caption| caption.part);
    captioned.for_each(|part| bodies[part as usize].has_caption = true);
    let (locked, mut parts) = with_names(board, which);
    parts.retain(|&part| silkscreen.is_on_board(&bodies[part as usize].outline));
    let is_needless = |part: &u32| which.is_none() && name::says_nothing(&board.footprints[*part as usize]);
    let (needless, parts): (Vec<u32>, Vec<u32>) = parts.into_iter().partition(is_needless);
    let mut labels = name::labels(rules, &parts);
    // The checks say nothing of letters beside the board, and would find these too small on it.
    let is_on_board = |label: &Label| silkscreen.is_on_board(&label.looks[0].outline);
    labels.retain(|label| is_on_board(label) || name::is_large_enough(rules, label));
    let is_on_board = |part: u32| silkscreen.is_on_board(&bodies[part as usize].outline);
    let on_board = caption::labels(captions.all).into_iter();
    labels.extend(on_board.filter(|label| label.part.is_none_or(is_on_board)));

    let mut left_out: std::collections::HashSet<ItemId> = labels.iter().map(|label| label.id).collect();
    left_out.extend(captions.replaced.iter().map(|&text| ItemId::Text(text)));
    left_out.extend(needless.iter().filter_map(|&part| name::id(board, part)));
    let surroundings = Surroundings::new(&silkscreen, rules, &bodies, left_out);
    let search = Search {
        rules,
        silkscreen: &silkscreen,
        bodies: &bodies,
        surroundings,
        captions: captions.all,
    };
    let chosen = search.choose(&mut labels, which.is_none(), goes_on)?;
    let mut names = outcome(&Chooser::new(&silkscreen, &labels), &labels, chosen, captions.all.len());
    names.hidden.extend(needless);
    names.hidden.sort_unstable();
    names.locked = locked;
    Some(names)
}

/// What the places are looked for with.
struct Search<'a> {
    rules: &'a Rules,
    silkscreen: &'a Silkscreen<'a>,
    bodies: &'a [Body],
    surroundings: Surroundings<'a>,
    captions: &'a [Caption],
}

impl Search<'_> {
    /// Gives each text places and picks one. Only those that find none get the lesser ones too, such as smaller letters.
    fn choose(&self, labels: &mut [Label], can_go: bool, goes_on: &(dyn Fn() -> bool + Sync)) -> Option<Vec<usize>> {
        let look = |label: &mut Label| goes_on().then(|| self.look(label));
        labels.par_iter_mut().map(look).collect::<Option<()>>()?;
        let mut has_all = vec![false; labels.len()];
        loop {
            let chooser = Chooser::new(self.silkscreen, labels);
            let chosen = chooser.choose(goes_on)?;
            let is_crowded = |label: usize| {
                let spot = &labels[label].spots[chosen[label]];
                spot.is_covered || labels[label].is_left_out(chosen[label]) || chooser.findings_of(&chosen, label) > 0
            };
            // Those with more places can take the room of one that had enough before.
            let crowded: Vec<bool> = (0..labels.len()).map(|n| !has_all[n] && is_crowded(n)).collect();
            if !crowded.contains(&true) {
                return Some(chosen);
            }
            let look = |((label, has_all), is_crowded): ((&mut Label, &mut bool), &bool)| {
                if *is_crowded && goes_on() {
                    self.look_further(label, can_go);
                    *has_all = true;
                }
            };
            labels.par_iter_mut().zip(&mut has_all).zip(&crowded).for_each(look);
        }
    }

    fn look(&self, label: &mut Label) {
        let What::Caption(caption) = label.what else {
            return self.surroundings.look_beside(label);
        };
        let caption = &self.captions[caption];
        let now = caption::as_it_is(self.rules, caption).into_iter().collect();
        self.surroundings.look_for(label, now, 0.0);
        // Where it can't stay it isn't on the board, which is its first spot.
        label.now = label.spots.len() - 1;
        let ways = caption::ways(self.rules, self.bodies, caption, false);
        self.surroundings.look_for(label, ways, MOVED);
    }

    fn look_further(&self, label: &mut Label, can_go: bool) {
        let (What::Name, Some(part)) = (label.what, label.part) else {
            let What::Caption(caption) = label.what else { return };
            let caption = &self.captions[caption];
            self.surroundings
                .look_for(label, caption::ways(self.rules, self.bodies, caption, true), MOVED);
            for (pins, cost) in caption::staggered(self.rules, self.bodies, caption) {
                self.surroundings.look_for_staggered(self.rules, label, pins, cost);
            }
            return;
        };
        let smaller = name::add_smaller(self.rules, label);
        self.surroundings.look_further(label, smaller);
        if can_go {
            name::let_go(label, &self.bodies[part as usize]);
        }
    }
}

/// The parts whose names are locked though they were asked for, and those whose names are to be placed.
fn with_names(board: &Board, which: Option<&[u32]>) -> (Vec<u32>, Vec<u32>) {
    let groups = Groups::on(board);
    let is_asked = |&part: &u32| match which {
        Some(parts) => parts.contains(&part),
        None => !groups.is_locked(Item::Footprint(part)),
    };
    let is_on_silk = |part: &u32| {
        let layer = name::name(board, *part)
            .filter(|text| text.visible)
            .map(|text| text.layer.0);
        layer
            .and_then(|n| board.layers.get(n as usize))
            .is_some_and(|l| l.kind == LayerKind::Silk)
    };
    let is_locked = |part: &u32| name_of_part(board, *part).is_some_and(|name| groups.is_locked(name));
    let all = 0..board.footprints.len() as u32;
    let (locked, free) = all.filter(is_asked).filter(is_on_silk).partition(is_locked);
    (if which.is_some() { locked } else { Vec::new() }, free)
}

/// What comes of the chosen spots. No name moves if there were fewer findings before.
fn outcome(chooser: &Chooser, labels: &[Label], mut chosen: Vec<usize>, captions: usize) -> Names {
    let now: Vec<usize> = labels.iter().map(|label| label.now).collect();
    let before = chooser.findings(&now);
    if chooser.findings(&chosen) > before {
        let names = (0..labels.len()).filter(|&label| labels[label].is_name());
        names.for_each(|name| chosen[name] = now[name]);
        chooser.settle(&mut chosen, |label| !labels[label].is_name());
    }
    let mut names = Names {
        findings: (before, chooser.findings(&chosen)),
        captions: vec![Vec::new(); captions],
        ..Names::default()
    };
    for (n, label) in labels.iter().enumerate() {
        let spot = &label.spots[chosen[n]];
        let part = match (label.what, label.part) {
            (What::Caption(caption), _) => {
                names.captions[caption] = label.texts(spot);
                if label.is_left_out(chosen[n]) {
                    names.no_room.push(caption);
                }
                continue;
            }
            (What::Name, Some(part)) => part,
            (What::Name, None) => continue,
        };
        names.looked_at += 1;
        if label.is_left_out(chosen[n]) {
            names.hidden.push(part);
        } else if chosen[n] != label.now {
            names.places.push(name::place_at(label, part, spot));
        }
        if chooser.findings_of(&chosen, n) > 0 {
            names.unclear.push(part);
        }
    }
    names
}
