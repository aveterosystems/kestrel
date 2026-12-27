//! New symbols with their fields.

use std::sync::Arc;

use ecad_edit::schematic::NewSymbol;
use ecad_model::*;

use crate::circuit::Piece;
use crate::patch::Placed;
use crate::symbols::{FieldSpot, stand_in, value_of};

/// The symbol of a part.
pub(super) fn part(piece: &Piece, placed: &Placed) -> NewSymbol {
    let outline = &placed.outline;
    let at = placed.at.point() + outline.offset;
    let turn = outline.turn;
    let mut fields = fields_of(&piece.def, &stand_in(at, turn.angle(), turn.mirror(), piece.body));
    // Only the reference and the value have places of their own.
    let is_placed = |name: &str| matches!(name, "Reference" | "Value");
    fields
        .iter_mut()
        .filter(|f| !is_placed(&f.name))
        .for_each(|f| f.text.visible = false);
    for (name, text) in &piece.fields {
        match fields.iter_mut().find(|f| f.name == *name) {
            Some(field) => field.text.text = text.clone(),
            None => fields.push(hidden(name, text, at)),
        }
    }
    for (name, spot) in std::iter::zip(["Reference", "Value"], outline.fields) {
        if let (Some(spot), Some(field)) = (spot, fields.iter_mut().find(|f| *f.name == *name)) {
            put_at(&mut field.text, spot.moved(placed.at.point()));
        }
    }
    NewSymbol {
        id: piece.id.clone(),
        angle: turn.angle(),
        mirror: turn.mirror(),
        unit: piece.unit,
        body: piece.body,
        reference: Some(piece.reference.clone()),
        fields: Some(fields),
        numbered: false,
        ..NewSymbol::new(piece.def.clone(), at)
    }
}

/// The symbol of a supply, which its value names.
pub(super) fn supply(def: &Arc<SymbolDef>, name: &Arc<str>, at: Point) -> NewSymbol {
    let mut fields = fields_of(def, &stand_in(at, 0.0, Mirror::None, 1));
    // The number of a supply means nothing to a reader, but some libraries show it.
    fields
        .iter_mut()
        .filter(|f| &*f.name != "Value")
        .for_each(|f| f.text.visible = false);
    if let Some(value) = fields.iter_mut().find(|f| &*f.name == "Value") {
        if let Some(text) = value_of(def) {
            value.text = SchText {
                at: text.at + at,
                ..text
            };
        }
        value.text.text = name.clone();
    }
    NewSymbol {
        fields: Some(fields),
        ..NewSymbol::new(def.clone(), at)
    }
}

fn put_at(text: &mut SchText, spot: FieldSpot) {
    text.at = spot.at;
    text.angle = 0.0;
    text.style = spot.style();
}

/// The fields of a library symbol, where they lie on the sheet. What starts with `ki_` is no field of a part.
fn fields_of(def: &SymbolDef, symbol: &Symbol) -> Vec<SchProperty> {
    let fields = def.properties.iter().filter(|p| !p.name.starts_with("ki_"));
    let on_sheet = |field: &SchProperty| {
        let mut field = field.clone();
        let text = &mut field.text;
        let look = (text.angle, text.style.h, text.style.v);
        (text.angle, text.style.h, text.style.v) = symbol.field_on_sheet(look);
        text.at = symbol.apply(text.at);
        text.src = None;
        field
    };
    fields.map(on_sheet).collect()
}

fn hidden(name: &Arc<str>, value: &Arc<str>, at: Point) -> SchProperty {
    let spot = FieldSpot { at, h: HAlign::Left };
    SchProperty {
        name: name.clone(),
        text: SchText {
            text: value.clone(),
            at,
            angle: 0.0,
            style: spot.style(),
            visible: false,
            boxed: None,
            src: None,
        },
    }
}
