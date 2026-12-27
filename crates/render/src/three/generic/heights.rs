//! How high a part stands whose footprint only shows its outline. A size written in its name or its description
//! comes first, then its maker's datasheet by series, then the usual height of its family.

use super::{
    Family, Form, Generic, axial,
    series::{RND_205, SERIES},
    series_connectors::CONNECTORS,
    series_controls::CONTROLS,
    series_modules::MODULES,
    tabbed::case,
    usual::usual,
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
    if matches!(generic.family, Family::AxialDiode | Family::AxialInductor)
        && let Some(long) = long(description)
    {
        return (axial::height([long, width], upright), Height::Written);
    }
    if let Some(height) = stems.iter().find_map(|stem| eia(stem)) {
        return (height, Height::Written);
    }
    match stems.iter().find_map(|stem| series(stem)) {
        Some((height, sheet)) => (height, Height::Datasheet(sheet)),
        None => (usual(generic), Height::Usual),
    }
}

/// The height of a tantalum capacitor, in tenths of a millimetre after its length and width: `CP_EIA-7260-15`.
fn eia(stem: &str) -> Option<f64> {
    let high = stem.strip_prefix("CP_EIA-")?.split(['-', '_']).nth(1)?;
    high.parse::<f64>().ok().map(|tenths| tenths / 10.0)
}

/// The length of an axial body, from `length*diameter=5.2*2.7mm^2`.
pub(super) fn long(description: &str) -> Option<f64> {
    let (_, after) = description.split_once("LENGTH*DIAMETER=")?;
    number(after).map(|(v, _)| v)
}

/// A height in a text: `D14mm_H7mm`, `L29.0-W12.7-H15.7`, `height 25mm`, or the third of three sizes whose first two
/// are near the outline's, such as `22.61x23.11x14.19mm`.
fn written(text: &str, size: [f64; 2]) -> Option<f64> {
    let text = text.to_uppercase().replace(" X ", "X").replace(" MM", "MM");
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
    // `2.5mm height` and `1mm overall height` say it before the word.
    let before = text.split_once("HEIGHT").and_then(|(before, _)| {
        let word = before
            .trim_end()
            .trim_end_matches("OVERALL")
            .trim_end()
            .rsplit([' ', ','])
            .next()?;
        word.strip_suffix("MM")?.parse().ok()
    });
    let word = text.split_once("HEIGHT").and_then(|(_, after)| {
        let after = after.trim_start_matches([' ', ':', '=']);
        number(after)
            .filter(|(_, rest)| rest.trim_start().starts_with("MM"))
            .map(|(v, _)| v)
    });
    let three = text.split([' ', '_', '(', ')']).find_map(|w| third(w, size));
    letter.or(word).or(before).or(three).filter(sensible)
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

/// The height of the longest series named in `stem`, from [`SERIES`], [`CONNECTORS`], [`CONTROLS`] or [`MODULES`], and whose it is.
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
        .chain(CONTROLS)
        .chain(MODULES)
        .filter(|(key, ..)| key.split('*').all(named));
    let (_, height, sheet) = rows.max_by_key(|(key, ..)| key.len())?;
    Some((*height, sheet))
}
