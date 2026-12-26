//! A reference or a value that is missing, without which a placed symbol cannot be told apart or ordered.

use ecad_model::{Point, SymbolDef};

use super::{Finding, Subject};

pub(super) fn check(s: &SymbolDef) -> Vec<Finding> {
    let mut found = vec![];
    for (name, said) in [
        ("Reference", "The symbol has no reference."),
        ("Value", "The symbol has no value."),
    ] {
        let field = s.properties.iter().enumerate().find(|(_, p)| &*p.name == name);
        if field.is_some_and(|(_, p)| !p.text.text.trim().is_empty()) {
            continue;
        }
        found.push(Finding {
            text: said.to_owned(),
            subjects: field.map(|(k, _)| Subject::Field(k)).into_iter().collect(),
            at: field.map_or(Point::ZERO, |(_, p)| p.text.at),
        });
    }
    found
}
