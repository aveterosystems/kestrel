//! The name of a part: what it looks like turned and with smaller letters, and which names may go where there is no
//! room.

use ecad_edit::{Command, Item as Edited, NamePlace, name_of_part};
use ecad_model::{Board, Footprint, Nm, Text};
use ecad_rules::{Constraint, Item, ItemId, Rules};

use super::body::Body;
use super::label::{Label, Look, Spot, What};

/// The least height of letters where the board sets no limit, which is what KiCad starts a board with.
const USUAL_LEAST: Nm = 800_000;
/// Heights are multiples of this, as somebody will read them.
const STEP: Nm = 10_000;
/// The longest that an 0805 is over its pads, for soldering by hand. Larger parts keep their names.
const SMALL_PART: Nm = 3_600_000;
/// What it costs to hide a name: less than to have it under another part or on a pad, and more than smaller letters.
const GONE: f64 = 0.75;

/// The names of some parts as they are and as they are read from the two directions. Parts whose name draws nothing are
/// left out.
pub(super) fn labels<'a>(rules: &'a Rules, parts: &[u32]) -> Vec<Label<'a>> {
    let board = rules.board();
    let turned = [0.0, 90.0].map(|angle| {
        let places = parts.iter().filter_map(|&part| place(board, part, angle, None));
        drawn(board, places.collect())
    });
    let label = |&part: &u32| {
        let Edited::Property(_, property) = name_of_part(board, part)? else {
            return None;
        };
        let footprint = &*board.footprints[part as usize];
        let text = name(board, part)?;
        let mut looks = vec![Look::of(rules, Some(footprint), vec![text.clone()], None)?];
        for board in turned.iter().flatten() {
            looks.extend(Look::of(rules, Some(footprint), vec![name(board, part)?.clone()], None));
        }
        (!looks[0].outline.is_empty()).then(|| Label {
            what: What::Name,
            part: Some(part),
            footprint: Some(footprint),
            id: ItemId::PropertyText(part, property),
            looks,
            spots: Vec::new(),
            now: 0,
        })
    };
    parts.iter().filter_map(label).collect()
}

/// Adds how the name looks with smaller letters, down to the least that the board allows. Gives which looks are new.
pub(super) fn add_smaller(rules: &Rules, label: &mut Label) -> std::ops::Range<usize> {
    let board = rules.board();
    let first = label.looks.len();
    let Some(part) = label.part else { return first..first };
    for letters in smaller(rules, &label.looks[0].texts[0], label.footprint) {
        for angle in [0.0, 90.0] {
            let place = place(board, part, angle, Some(letters));
            let drawn = drawn(board, place.into_iter().collect());
            if let Some(text) = drawn.as_ref().and_then(|board| name(board, part)) {
                let look = Look::of(rules, label.footprint, vec![text.clone()], Some(letters));
                label.looks.extend(look);
            }
        }
    }
    first..label.looks.len()
}

/// Whether the letters of a name are as large as the board asks for, as they are now.
pub(super) fn is_large_enough(rules: &Rules, label: &Label) -> bool {
    let text = &label.looks[0].texts[0];
    let style = &text.style;
    let is_at_least = |v: Nm, constraint| v >= least(rules, text, label.footprint, constraint);
    is_at_least(style.size.1, Constraint::TextHeight) && is_at_least(ecad_text::pen(style), Constraint::TextThickness)
}

/// The least that the board allows of a text.
pub(super) fn least(rules: &Rules, text: &Text, part: Option<&Footprint>, constraint: Constraint) -> Nm {
    let asked = rules.ask(constraint, Item::Text(text, part), None, Some(text.layer));
    asked.min.unwrap_or(0)
}

/// The heights and strokes of letters between what a text has and the least the board allows, the larger first.
pub(super) fn smaller(rules: &Rules, text: &Text, part: Option<&Footprint>) -> Vec<(Nm, Nm)> {
    let style = &text.style;
    let (width, height) = style.size;
    let pen = ecad_text::pen(style);
    let least_pen = least(rules, text, part, Constraint::TextThickness);
    let least_height = match least(rules, text, part, Constraint::TextHeight) {
        0 => USUAL_LEAST,
        least => least,
    };
    // Strokes are never wider than a quarter of the narrower side of a letter, so letters can be too small for them.
    let for_pen = 4 * least_pen * height / width.min(height).max(1);
    let least_height = least_height.max(for_pen);
    if height <= least_height {
        return Vec::new();
    }
    let between = ((height + least_height) / 2 / STEP * STEP).max(least_height);
    let mut heights = vec![between, least_height];
    heights.dedup();
    let letters = |new: Nm| (new, (pen * new / height).max(least_pen));
    heights.into_iter().map(letters).collect()
}

fn place(board: &Board, part: u32, angle: f64, letters: Option<(Nm, Nm)>) -> Option<NamePlace> {
    let at = board.footprints[part as usize].place.apply(name(board, part)?.at);
    Some(NamePlace {
        part,
        at,
        angle,
        letters,
    })
}

/// The board with names put as the command would put them, so that what is weighed is what comes out.
fn drawn(board: &Board, places: Vec<NamePlace>) -> Option<Board> {
    Command::PlaceNames(places).on(board).ok().map(|outcome| outcome.board)
}

pub(super) fn name(board: &Board, part: u32) -> Option<&Text> {
    let Edited::Property(f, property) = name_of_part(board, part)? else {
        return None;
    };
    board.footprints[f as usize].properties[property as usize].text.as_ref()
}

/// Where the checks have the name of a part.
pub(super) fn id(board: &Board, part: u32) -> Option<ItemId> {
    match name_of_part(board, part)? {
        Edited::Property(part, property) => Some(ItemId::PropertyText(part, property)),
        _ => None,
    }
}

/// A name at a spot, as the command takes it.
pub(super) fn place_at(label: &Label, part: u32, spot: &Spot) -> NamePlace {
    let look = &label.looks[spot.look];
    NamePlace {
        part,
        at: look.at + spot.by,
        angle: look.angle,
        letters: look.letters,
    }
}

/// Whether the name of a part tells nobody anything, as nothing is fitted there.
pub(super) fn says_nothing(footprint: &Footprint) -> bool {
    let library = footprint.library.split(':').next().unwrap_or_default();
    matches!(library, "MountingHole" | "Fiducial") || matches!(letters_of(footprint.reference()), "H" | "MH" | "FID")
}

/// Lets the name of a small resistor, capacitor, inductor or ferrite bead go, once no better place is left.
pub(super) fn let_go(label: &mut Label, body: &Body) {
    let Some(footprint) = label.footprint else { return };
    let is_passive = matches!(letters_of(footprint.reference()), "R" | "C" | "L" | "FB");
    let size = body.outline.bounds.max - body.outline.bounds.min;
    if is_passive && footprint.pads.len() == 2 && size.x.max(size.y) <= SMALL_PART {
        label.looks.push(Look::none(label.looks[0].layer));
        label.spots.push(Spot::none(label.looks.len() - 1, GONE));
    }
}

fn letters_of(reference: &str) -> &str {
    reference.trim_end_matches(|c: char| !c.is_ascii_alphabetic())
}
