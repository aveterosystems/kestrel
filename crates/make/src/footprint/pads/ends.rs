//! Parts with two ends.

use super::Pad;
use crate::footprint::{
    Package, Style,
    goals::Table,
    lands::{Lands, Range},
};

pub(super) fn pads(package: &Package, notes: &mut Vec<String>) -> Result<Vec<Pad>, String> {
    let ([length, width], place) = match &package.land {
        Some(land) => {
            notes.push("Pads as the land pattern gives them.".into());
            (
                [land.length, land.width].map(|size| size.usual_mm()),
                land.apart[0].usual_mm() / 2.,
            )
        }
        None => from_leads(package, notes)?,
    };
    let pad = |number: &str, x: f64| Pad::flat(number, [x, 0.], [length, width]);
    Ok(vec![pad("1", -place), pad("2", place)])
}

fn from_leads(package: &Package, notes: &mut Vec<String>) -> Result<([f64; 2], f64), String> {
    let body = package.needed(package.body, "The size of the body")?;
    let [end, _] = package.leads(&package.lead_length, "The length of the ends")?;
    // The ends are as wide as the body unless the drawing says otherwise.
    let [width, _] = package.leads(&package.lead_width, "").unwrap_or([body[1]; 2]);
    let goals = table(package.style, body[0].usual_mm()).goals(package.density);
    notes.push(goals.said(package.density));
    let span = package.span.map_or(body[0], |span| span[0]);
    let lands = Lands::new(Range::from(span), end, width, &goals);
    if lands.gap <= 0. {
        return Err("The two pads would touch. Check the length of the ends.".into());
    }
    let (length, place) = lands.length_and_place();
    Ok(([length, lands.width], place))
}

pub(in crate::footprint) fn table(style: Style, length: f64) -> Table {
    match style {
        Style::Melf => Table::Melf,
        Style::Folded => Table::Folded,
        _ if length < 1.599 => Table::SmallChip,
        _ => Table::Chip,
    }
}
