//! How high a part stands whose footprint only shows its outline. A size written in its name or its description
//! comes first, then its maker's datasheet by series, then the usual height of its family.

use super::{
    Family, Form, Generic, axial,
    series::{RND_205, SERIES},
    series_connectors::CONNECTORS,
    tabbed::case,
    tails::Contacts,
};

/// Where a height came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Height {
    /// The footprint's name or its description.
    Written,
    /// The datasheet of this series.
    Datasheet(&'static str),
    /// Nothing said it, so it is what most parts of the family have.
    Usual,
}

/// The height in millimetres of a part named `stems`, and where that came from.
pub(super) fn height(generic: &Generic, stems: &[String], description: &str) -> (f64, Height) {
    let [length, width, _] = generic.mm();
    let size = [length, width];
    let texts = || stems.iter().map(String::as_str).chain([description]);
    if let Some(height) = texts().find_map(|t| written(t, size)) {
        return (height, Height::Written);
    }
    let upright = generic.form == Form::Upright;
    if let Some(case) = case(&generic.name).filter(|_| generic.family == Family::TabPackage) {
        return (
            case.height(upright),
            case.sheet.map_or(Height::Usual, Height::Datasheet),
        );
    }
    if generic.family == Family::AxialDiode
        && let Some(long) = long(description)
    {
        return (axial::height([long, width], upright), Height::Written);
    }
    match stems.iter().find_map(|stem| series(stem)) {
        Some((height, sheet)) => (height, Height::Datasheet(sheet)),
        None => (usual(generic, size), Height::Usual),
    }
}

/// The length of an axial body, from `length*diameter=5.2*2.7mm^2`.
fn long(description: &str) -> Option<f64> {
    let (_, after) = description.split_once("LENGTH*DIAMETER=")?;
    number(after).map(|(v, _)| v)
}

/// A height in a text: `D14mm_H7mm`, `L29.0-W12.7-H15.7`, `height 25mm`, or the third of three sizes whose first two
/// are near the outline's, such as `22.61x23.11x14.19mm`.
fn written(text: &str, size: [f64; 2]) -> Option<f64> {
    let text = text.to_uppercase().replace(" X ", "X");
    let sensible = |h: &f64| (0.2..100.0).contains(h);
    let words = || text.split(['_', '-', ' ', ',', ';', '(', ')']);
    let sized = words().any(|w| {
        ["L", "BD"]
            .iter()
            .any(|l| w.strip_prefix(l).is_some_and(|v| v.parse::<f64>().is_ok()))
    });
    let letter = words().find_map(|w| {
        let value = w.strip_prefix('H')?;
        let in_mm = value.strip_suffix("MM");
        in_mm.or(sized.then_some(value))?.parse().ok()
    });
    let word = text.split_once("HEIGHT").and_then(|(_, after)| {
        let after = after.trim_start_matches([' ', ':', '=']);
        number(after)
            .filter(|(_, rest)| rest.trim_start().starts_with("MM"))
            .map(|(v, _)| v)
    });
    let three = text.split([' ', '_', '(', ')']).find_map(|w| third(w, size));
    letter.or(word).or(three).filter(sensible)
}

/// The last of three sizes in millimetres, if the others are near the body's.
fn third(word: &str, size: [f64; 2]) -> Option<f64> {
    let word = word
        .trim_end_matches([',', '.', ';'])
        .strip_suffix("MM")?
        .replace(',', ".");
    let sizes: Vec<f64> = word.split('X').map(|v| v.parse().ok()).collect::<Option<_>>()?;
    let [a, b, height] = sizes[..] else { return None };
    // Some give the size with its leads, which stand out by up to half of a small body.
    let near = |a: f64, b: f64| a > b * 0.8 && a < b * 1.5;
    let fits = near(a.max(b), size[0].max(size[1])) && near(a.min(b), size[0].min(size[1]));
    fits.then_some(height)
}

/// The number a text starts with, and what follows it.
fn number(text: &str) -> Option<(f64, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(text.len());
    Some((text[..end].parse().ok()?, &text[end..]))
}

/// The height of the longest series named in `stem`, from [`SERIES`] or [`CONNECTORS`], and whose it is.
fn series(stem: &str) -> Option<(f64, &'static str)> {
    if let Some(number) = stem
        .split_once("RND_205-")
        .and_then(|(_, n)| n.get(..5)?.parse::<u32>().ok())
    {
        let (_, _, height) = *RND_205
            .iter()
            .find(|(first, last, _)| (*first..=*last).contains(&number))?;
        return Some((height, "RND 205"));
    }
    // A series ends where the kind of character changes, so that `TEN10` is not found in `TEN100`.
    let same =
        |a: char, b: char| (a.is_ascii_digit() && b.is_ascii_digit()) || (a.is_alphabetic() && b.is_alphabetic());
    let named = |part: &str| {
        stem.match_indices(part).any(|(at, _)| {
            let before = stem[..at].chars().next_back();
            let ends = part.chars().next_back().zip(stem[at + part.len()..].chars().next());
            !before.is_some_and(char::is_alphanumeric) && !ends.is_some_and(|(a, b)| same(a, b))
        })
    };
    let rows = SERIES
        .iter()
        .chain(CONNECTORS)
        .filter(|(key, ..)| key.split('*').all(named));
    let (_, height, sheet) = rows.max_by_key(|(key, ..)| key.len())?;
    Some((*height, sheet))
}

/// What most parts of a family have, where nothing narrower is known. Each figure is one of [`SERIES`] or a standard.
fn usual(generic: &Generic, size: [f64; 2]) -> f64 {
    let (long, wide) = (size[0].max(size[1]), size[0].min(size[1]));
    let through = generic.terminals.iter().any(|t| t.hole);
    match generic.family {
        Family::WireHeader | Family::LockHeader | Family::CellHeader | Family::BoxHeader => connector(generic),
        // The cap of a TO-46 is low, that of a TO-99 for amplifiers half as high as it is wide, and others are higher.
        Family::MetalCan if generic.name.contains("TO-46") => 2.6,
        Family::MetalCan
            if ["TO-75", "TO-78", "TO-99", "TO-100"]
                .iter()
                .any(|n| generic.name.contains(n)) =>
        {
            4.7
        }
        Family::MetalCan if wide > 7.0 => 6.6,
        Family::MetalCan => 5.3,
        Family::SmallTransistor if generic.form == Form::Upright => 4.5,
        Family::SmallTransistor => 3.6,
        // A bare diode in glass or plastic is near twice as long as thick.
        Family::AxialDiode => axial::height([wide * 2.0, wide], generic.form == Form::Upright),
        // Signal relays, such as Axicom's IM, are near 5.7 mm high.
        Family::Relay if long < 15.5 => 5.65,
        // Low power relays, such as Omron's G2RL, are 15 to 16 mm high.
        Family::Relay => 15.7,
        // Most converters in SIP and DIP cases are 10.2 mm high.
        Family::PowerModule => 10.2,
        // Parts for a few watts are near two thirds of their width; small ones for signals near 5.5 mm.
        Family::Transformer | Family::OpenTransformer => (wide * 0.6).max(5.5),
        // The core and a layer of wire on both sides, as on Amidon's T30 to T50.
        Family::Toroid => long * 0.45,
        // Such as Star Micronics' QMX, and Murata's PKLCS1212E for surface mounting.
        Family::Buzzer => {
            if through {
                9.0
            } else {
                3.0
            }
        }
        // Fuses and gas discharge tubes have a round or a square section.
        Family::Fuse | Family::GasTube => wide,
        // The plastic of a regular blade fuse in ISO 8820-3 over the board, and of a mini one.
        Family::BladeFuse => long * 0.62,
        Family::ResettableFuse => (long * 1.3).min(30.0),
        // A 5 mm fuse stands 2 mm over the board in its clips, a 6.3 mm one the same.
        Family::FuseClips => wide.min(6.5) + 2.0,
        // An upright holder has to be longer than its 20 mm fuse; Schurter's FPG4 is 32.6 mm high.
        Family::FuseHolder if long < 17.0 && long < wide * 1.2 => 32.6,
        // Keystone's 3555 for blade fuses is this high.
        Family::FuseHolder if through => 11.3,
        Family::FuseHolder => (wide * 1.1).max(4.0),
        // Blocks for surface mounting take a wire pushed in, and are near as high as one pole is wide.
        Family::TerminalBlock if !through => 4.0,
        // Screw terminals with 5 mm pitch are 10 mm high most often.
        _ => 10.0,
    }
}

/// What connectors have that take a plug on wires, which goes by the way from one contact to the next.
fn connector(generic: &Generic) -> f64 {
    let contacts = Contacts::new(generic);
    let upright = generic.form == Form::Upright;
    match generic.family {
        // The box of DIN 41651 is near 9 mm high, and as wide.
        Family::BoxHeader if contacts.pitch < 2.4 => 6.5,
        Family::BoxHeader => 9.0,
        // The cavities of Molex's Mini-Fit Jr are as deep as three contacts are apart, and its walls add 1.2 mm.
        Family::CellHeader if upright => contacts.pitch * 3.05,
        Family::CellHeader => contacts.rows.len() as f64 * contacts.pitch + 1.2,
        // JST's VH, at 3.96 mm.
        Family::LockHeader if upright => contacts.pitch * 2.75,
        // JST's series from 0.8 mm (SUR) to 2.5 mm (XH) are within a fifth of these.
        _ if upright => (contacts.pitch * 3.0).min(12.0),
        _ => (contacts.pitch * 2.4).min(9.0),
    }
}
