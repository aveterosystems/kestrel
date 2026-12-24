//! Variables nobody knows, field names, net classes and messages written on the sheet.
//!
//! Ported from KiCad: ERC_TESTER::TestTextVars, TestFieldNameWhitespace and TestMissingNetclasses of
//! eeschema/erc/erc.cpp.
//! Copyright (C) 2011 Wayne Stambaugh <stambaughw@gmail.com>
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::collections::HashSet;

use ecad_model::*;
use ecad_nets::{Item, Owner};

use super::checker::Checker;
use super::{Kind, Spot};

/// Something written on a sheet.
struct Written<'a> {
    spot: Spot,
    at: Point,
    owner: Owner,
    text: &'a str,
    /// The name of the field it is in.
    field: Option<&'a str>,
}

pub(super) fn check(c: &mut Checker) {
    for instance in 0..c.pages.len() {
        for written in written(c, instance as u32) {
            check_text(c, &written);
            if let Some(name) = written.field {
                check_field_name(c, &written, name);
                check_net_class(c, &written, name);
            }
        }
    }
}

fn written<'a>(c: &Checker<'a>, instance: u32) -> Vec<Written<'a>> {
    let sheet = c.sheet(instance);
    let mut all = vec![];
    for (i, symbol) in sheet.symbols.iter().enumerate() {
        let owner = Owner::Symbol(i);
        for (n, p) in symbol.properties.iter().enumerate() {
            let spot = (instance, Item::Field(i as u32, n as u32));
            all.push(Written {
                spot,
                at: p.text.at,
                owner,
                text: &p.text.text,
                field: Some(&p.name),
            });
        }
        let unit = c.pages[instance as usize].unit(symbol);
        for text in ecad_nets::bodies(sheet, symbol, unit).flat_map(|u| &u.texts) {
            let (spot, at) = ((instance, Item::Symbol(i as u32)), symbol.apply(text.at));
            all.push(Written {
                spot,
                at,
                owner,
                text: &text.text,
                field: None,
            });
        }
    }
    for (i, label) in sheet.labels.iter().enumerate() {
        for p in &label.properties {
            let (spot, owner) = ((instance, Item::Label(i as u32)), Owner::Label(i));
            all.push(Written {
                spot,
                at: label.at,
                owner,
                text: &p.value,
                field: Some(&p.name),
            });
        }
    }
    for (i, child) in sheet.children.iter().enumerate() {
        let owner = Owner::Child(i);
        for p in &child.properties {
            let spot = (instance, Item::Sheet(i as u32));
            all.push(Written {
                spot,
                at: p.text.at,
                owner,
                text: &p.text.text,
                field: Some(&p.name),
            });
        }
        for (n, pin) in child.pins.iter().enumerate() {
            let spot = (instance, Item::SheetPin(i as u32, n as u32));
            all.push(Written {
                spot,
                at: pin.at,
                owner,
                text: &pin.text,
                field: None,
            });
        }
    }
    // The loader lists what labels show among the texts as well.
    let on_labels: HashSet<&str> = sheet
        .labels
        .iter()
        .flat_map(|l| &l.properties)
        .map(|p| &*p.value)
        .collect();
    for (i, text) in sheet.texts.iter().enumerate() {
        if !on_labels.contains(&*text.text) {
            let spot = (instance, Item::Text(i as u32));
            all.push(Written {
                spot,
                at: text.at,
                owner: Owner::Sheet,
                text: &text.text,
                field: None,
            });
        }
    }
    all
}

fn check_text(c: &mut Checker, written: &Written) {
    let messages = messages(written.text);
    for (kind, message) in &messages {
        c.report_at(*kind, vec![written.spot], written.at, (*message).to_owned());
    }
    if !messages.is_empty() || !written.text.contains("${") {
        return;
    }
    let page = &c.pages[written.spot.0 as usize];
    let shown = page.shown(written.owner, written.text);
    let unknown = variables(&shown).find(|name| !is_known(c.settings, name));
    if let Some(name) = unknown {
        let text = format!("Nothing is called {name}, so ${{{name}}} stays as it is.");
        c.report_at(Kind::UnresolvedVariable, vec![written.spot], written.at, text);
    }
}

/// `${ERC_WARNING text}` and `${ERC_ERROR text}`, which people write to be reminded of something.
fn messages(text: &str) -> Vec<(Kind, &str)> {
    let mut all = vec![];
    for (kind, start) in [(Kind::TextWarning, "${ERC_WARNING"), (Kind::TextError, "${ERC_ERROR")] {
        for (at, _) in text.match_indices(start) {
            let end = text[at..].find('}').map(|e| at + e);
            if let Some(end) = end.filter(|_| !text[..at].ends_with('\\')) {
                all.push((kind, text[at + start.len()..end].trim_start()));
            }
        }
    }
    all
}

/// The names of the variables in a text.
fn variables(text: &str) -> impl Iterator<Item = &str> {
    let starts = text.match_indices("${").map(|(at, _)| at + 2);
    starts.filter_map(|at| text[at..].find('}').map(|end| &text[at..at + end]))
}

/// Whether a variable that [`ecad_nets::Page::shown`] leaves alone means something all the same: to
/// the project, to labels, to the simulator or as a folder.
fn is_known(settings: &ErcSettings, name: &str) -> bool {
    const ELSEWHERE: [&str; 4] = ["INTERSHEET_REFS", "NET_CLASS", "KIPRJMOD", "OP"];
    let first = name.split([':', '.', '(']).next().unwrap_or(name);
    settings.variables.contains_key(name) || ELSEWHERE.contains(&first) || name.starts_with("KICAD")
}

fn check_field_name(c: &mut Checker, written: &Written, name: &str) {
    if name.trim() != name {
        let text = format!("The field name \"{name}\" has spaces before or after it.");
        c.report_at(Kind::FieldNameWhitespace, vec![written.spot], written.at, text);
    }
}

fn check_net_class(c: &mut Checker, written: &Written, name: &str) {
    // Labels show the field with a space, and older files have it so.
    let shown = name == "Net Class" && matches!(written.owner, Owner::Label(_));
    if name != "Netclass" && !shown {
        return;
    }
    let class = c.pages[written.spot.0 as usize].shown(written.owner, written.text);
    let known = c.settings.net_classes.iter().any(|k| **k == *class);
    // A name with a sum that was not worked out may well be there.
    if !known && !class.is_empty() && class != "Default" && !class.contains("@{") {
        let text = format!("The project has no net class {class}.");
        c.report(Kind::UndefinedNetclass, vec![written.spot], text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_found_in_a_text() {
        let text = r"a ${ERC_WARNING check this} b ${ERC_ERROR  now} \${ERC_ERROR not this} ${ERC_ERROR open";
        assert_eq!(
            messages(text),
            [(Kind::TextWarning, "check this"), (Kind::TextError, "now")]
        );
    }
}
