//! The nets that are to be routed, as pieces of copper to be joined.

use ecad_connect::{Connectivity, ItemId as Joined};
use ecad_model::{Nm, Point};
use ecad_rules::shape::Outline;
use ecad_rules::{Item, ItemId, Rules};

use crate::many::board::grid::{Grid, Place};
use crate::many::board::pours::{Pour, Pours};
use crate::many::board::walls::{FREE, Walls, owner};
use crate::many::nets::leaving::{Leaving, leaving};
use crate::many::nets::passing::{Passed, Passing};
use crate::many::search::seek::Spots;
use crate::many::widths::brushes::{Brushes, Own};
use crate::many::widths::chain::Near;

/// One piece of copper that a net is in.
#[derive(Clone, Debug, Default)]
pub(in crate::many) struct Piece {
    pub has_pad: bool,
    pub items: Vec<Joined>,
    /// Where a track has room on it, in order. The other tracks of a net that passes a part keep off these.
    pub places: Vec<Place>,
    /// Those of them where a track may start or end, in order. In a pad it is the one nearest its middle.
    pub starts: Vec<Place>,
    /// The filled areas in it, where a track may end as well.
    pub pours: Vec<Pour>,
    /// Where it is, for finding what is nearest.
    pub at: Vec<Point>,
    /// How wide its widest pad is, across its shorter side.
    pub pad_width: Nm,
}

impl Piece {
    pub fn spots(&self) -> Spots {
        let mut spots = Spots::default();
        spots.add(self);
        spots
    }

    /// Whether what ends at a place is joined to it.
    pub fn holds(&self, place: Place, pours: &Pours) -> bool {
        let pour = pours.at(place);
        pour != 0 && self.pours.contains(&pour) || self.starts.binary_search(&place).is_ok()
    }
}

/// What is to be done for one net.
#[derive(Clone, Debug)]
pub(in crate::many) struct Line {
    pub own: Own,
    pub pieces: Vec<Piece>,
    /// Where its tracks may be narrow, in the order of the places.
    pub narrow: Vec<Nearby>,
    /// Which ways out of its pads are straight.
    pub leaving: Leaving,
    /// What it passes before it goes on.
    pub passed: Option<Passed>,
    /// How wide its tracks usually are, on the layer where they are widest.
    pub usual: Nm,
    /// From 0 to 100, what the net itself asks for. Those with more are laid first.
    pub priority: u8,
    /// How far its pieces are spread, as the shortest nets are laid first.
    pub spread: Nm,
}

/// A place where a net may be narrow, and the piece of it that is there.
#[derive(Clone, Copy, Debug)]
pub(in crate::many) struct Nearby {
    pub place: Place,
    pub near: Near,
    pub piece: Option<usize>,
}

impl Line {
    /// Whether it goes down into areas of its own. Its vias stand beside its pads, not in rows.
    pub fn has_area(&self) -> bool {
        self.pieces.iter().any(|piece| !piece.pours.is_empty())
    }

    /// The piece that a place where the net may be narrow is in.
    pub fn piece_at(&self, place: Place) -> Option<usize> {
        self.nearby(place)?.piece
    }

    pub fn near(&self, place: Place) -> Near {
        self.nearby(place).map_or(Near::Board, |nearby| nearby.near)
    }

    /// Whether a step to a place is at a pad, and not straight out of it or into it.
    pub fn is_askew(&self, to: Place, way: usize) -> bool {
        let found = self.leaving.binary_search_by_key(&to, |(place, _)| *place);
        found.is_ok_and(|n| self.leaving[n].1 & (1 << way) == 0)
    }

    fn nearby(&self, place: Place) -> Option<&Nearby> {
        let n = self.narrow.binary_search_by_key(&place, |nearby| nearby.place).ok()?;
        self.narrow.get(n)
    }

    /// Whether a neck that comes to a piece ends there, as its area or its wide pad takes the heat.
    pub fn ends_necks(&self, piece: usize) -> bool {
        let piece = &self.pieces[piece];
        !piece.pours.is_empty() || piece.pad_width >= self.usual
    }

    /// Notes which pieces are where. Again once some of them are gone.
    pub fn note_pieces(&mut self) {
        let mut pieces: Vec<(Place, usize)> = Vec::new();
        if !self.narrow.is_empty() {
            let of_pieces = self.pieces.iter().enumerate();
            pieces.extend(of_pieces.flat_map(|(n, piece)| piece.starts.iter().map(move |&place| (place, n))));
            pieces.sort_unstable();
        }
        let ends: Vec<bool> = (0..self.pieces.len()).map(|n| self.ends_necks(n)).collect();
        for nearby in &mut self.narrow {
            let found = pieces.binary_search_by_key(&nearby.place, |(place, _)| *place).ok();
            nearby.piece = found.map(|at| pieces[at].1);
            nearby.near = match nearby.piece {
                Some(piece) if ends[piece] => Near::End,
                Some(_) => Near::Pad,
                None => Near::Board,
            };
        }
    }
}

/// The whole task: for each net that is still in several pieces, what they are.
pub(in crate::many) fn lines(
    rules: &Rules,
    joined: &Connectivity,
    grid: &Grid,
    all: &Brushes,
    walls: &Walls,
    passing: &[Passing],
    pours: &mut Pours,
) -> Vec<Line> {
    let mut of_net = |own: &Own| {
        let brushes = [own.track(false), own.track(true)];
        let is_open = |place: Place| {
            let by = brushes.map(|brush| walls.tracks[brush].owner[place as usize]);
            by.into_iter().any(|by| by == FREE || by == owner(own.net))
        };
        let pieces = joined
            .clusters(own.net)
            .filter_map(|items| piece(rules, grid, items, pours, is_open));
        let pieces = worth_joining(pieces.collect(), pours);
        let widths = all.tracks[own.wide].widths.iter();
        let mut line = Line {
            own: *own,
            usual: widths.copied().max().unwrap_or(0),
            priority: rules.board().routing_of(own.net).map_or(0, |own| own.priority),
            narrow: narrow(rules, grid, own, &pieces),
            leaving: leaving(rules, grid, &pieces),
            spread: spread(&pieces),
            passed: Passed::of(passing, own.net, &pieces, rules, grid),
            pieces,
        };
        line.note_pieces();
        line
    };
    all.of.iter().map(&mut of_net).collect()
}

/// The pieces with pads, and the largest area of the net even if nothing leads to it yet, as it is there to be used.
/// The one with the largest area comes first, so that the others are joined to that.
fn worth_joining(mut pieces: Vec<Piece>, pours: &Pours) -> Vec<Piece> {
    let size = |piece: &Piece| piece.pours.iter().map(|&pour| pours.size(pour)).max().unwrap_or(0);
    pieces.sort_by_key(|piece| std::cmp::Reverse((is_run(piece), size(piece))));
    let mut n = 0;
    pieces.retain(|piece| {
        n += 1;
        n == 1 && size(piece) > 0 || piece.has_pad || is_run(piece)
    });
    pieces
}

/// zz: a run that somebody drew, joined to nothing yet
fn is_run(piece: &Piece) -> bool {
    !piece.has_pad && piece.items.len() > 1 && piece.items.iter().all(|item| matches!(item, Joined::Track(_)))
}

/// A piece with the places of it where a track has room.
fn piece(
    rules: &Rules,
    grid: &Grid,
    items: Vec<Joined>,
    pours: &mut Pours,
    is_open: impl Fn(Place) -> bool,
) -> Option<Piece> {
    let board = rules.board();
    let mut piece = Piece::default();
    for &item in &items {
        let Some(id) = named(item) else {
            if let Some((pour, places)) = pours.add(board, grid, item) {
                piece.pours.push(pour);
                piece.starts.extend(places.into_iter().filter(|&place| is_open(place)));
            }
            continue;
        };
        let Some(found) = id.find(board) else { continue };
        if let Item::Pad(_, pad) = found {
            piece.has_pad = true;
            piece.pad_width = piece.pad_width.max(pad.size.0.min(pad.size.1));
        }
        piece.at.push(middle(found));
        for (n, &layer) in grid.layers.iter().enumerate() {
            if found.layers(board).contains(layer) {
                let outline = rules.outline(found, layer);
                let mut places = inside(grid, n, &outline);
                places.retain(|&place| is_open(place));
                match found {
                    // From its middle a track leaves it straight, and has as much room on both sides as there is.
                    Item::Pad(..) => piece.starts.extend(nearest(grid, &places, middle(found))),
                    _ => piece.starts.extend(&places),
                }
                piece.places.extend(places);
            }
        }
    }
    piece.places.extend(&piece.starts);
    for places in [&mut piece.places, &mut piece.starts] {
        places.sort_unstable();
        places.dedup();
    }
    piece.items = items;
    // A stray track alone is nothing that a net needs joined.
    (piece.has_pad || !piece.pours.is_empty() || is_run(&piece)).then_some(piece)
}

/// The same item as the rules name it, unless it is a filled area.
pub(in crate::many) fn named(item: Joined) -> Option<ItemId> {
    Some(match item {
        Joined::Track(n) => ItemId::Track(n as u32),
        Joined::Via(n) => ItemId::Via(n as u32),
        Joined::Pad { footprint, pad } => ItemId::Pad(footprint as u32, pad as u32),
        Joined::Shape(n) => ItemId::Shape(n as u32),
        Joined::Drawn { .. } | Joined::Fill { .. } => return None,
    })
}

fn middle(item: Item) -> Point {
    match item {
        Item::Pad(part, pad) => ecad_rules::shape::pad_centre(pad, &part.place),
        Item::Via(via) => via.at,
        Item::Track(track) => match track.shape {
            ecad_model::TrackShape::Line { start, .. } => start,
            ecad_model::TrackShape::Arc(arc) => arc.start,
        },
        _ => Point::default(),
    }
}

/// The one of some places on a layer that is nearest to a point.
fn nearest(grid: &Grid, places: &[Place], to: Point) -> Option<Place> {
    places.iter().copied().min_by(|&a, &b| {
        let far = |place| grid.point_of(place).distance(to);
        far(a).total_cmp(&far(b))
    })
}

/// The places whose middle is in an outline.
pub(in crate::many) fn inside(grid: &Grid, layer: usize, outline: &Outline) -> Vec<Place> {
    let window = grid.window(outline.bounds);
    let mut places = Vec::new();
    for y in window.top..=window.bottom {
        let row = (window.left..=window.right).filter(|&x| outline.contains(grid.point(x, y)));
        places.extend(row.map(|x| grid.place(layer, x, y)));
    }
    places
}

/// The places near the pads of a net, on their layers. None where it may be narrow anywhere.
fn narrow(rules: &Rules, grid: &Grid, own: &Own, pieces: &[Piece]) -> Vec<Nearby> {
    let Some((_, far)) = own.narrow.filter(|_| !own.is_narrow_anywhere()) else {
        return Vec::new();
    };
    let board = rules.board();
    let mut places = Vec::new();
    let pads = pieces
        .iter()
        .flat_map(|piece| &piece.items)
        .filter_map(|&item| named(item));
    for id in pads.filter(|id| matches!(id, ItemId::Pad(..))) {
        let Some(pad) = id.find(board) else { continue };
        for (n, &layer) in grid.layers.iter().enumerate() {
            if pad.layers(board).contains(layer) {
                places.extend(inside(grid, n, &rules.outline(pad, layer).grown(far)));
            }
        }
    }
    places.sort_unstable();
    places.dedup();
    let nearby = |place| Nearby {
        place,
        near: Near::Board,
        piece: None,
    };
    places.into_iter().map(nearby).collect()
}

fn spread(pieces: &[Piece]) -> Nm {
    let all = ecad_model::Rect::around(pieces.iter().flat_map(|piece| piece.at.iter().copied()));
    // Loose tracks without a pad are no pieces.
    if all.is_empty() {
        return 0;
    }
    (all.max.x - all.min.x) + (all.max.y - all.min.y)
}
