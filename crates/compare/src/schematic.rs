//! What changed in a schematic, as its netlist has it: the parts with their fields, and the nets of their pins.
//! A part is the same when its main symbol has the same uuid path, as KiCad links a footprint to its symbol.

use std::collections::{BTreeSet, HashMap};

use ecad_check::parity::{Part, netlist};
use ecad_model::Schematic;
use ecad_nets::Nets;

use crate::difference::{Difference, How, Kind, Place, in_order};
use crate::nets;
use crate::pairs::pairs;
use crate::words::{Field, what_changed};

/// Everything added, removed and changed from the earlier schematic to the one now.
pub fn schematics(before: &Schematic, now: &Schematic) -> Vec<Difference> {
    let (old, new) = (netlist(before, &Nets::build(before)), netlist(now, &Nets::build(now)));
    let key = |parts: &[Part]| -> Vec<String> {
        let own = |p: &Part| p.links.first().cloned().unwrap_or_else(|| format!("~{}", p.reference));
        parts.iter().map(own).collect()
    };
    let found = pairs(key(&old), key(&new));
    let place = |b: Option<&Part>, n: Option<&Part>| Place::Sheet {
        before: b.map_or_else(Vec::new, |p| p.symbols.clone()),
        now: n.map_or_else(Vec::new, |p| p.symbols.clone()),
    };
    let one = |how, part: &Part, what, b, n| Difference {
        kind: Kind::Part,
        how,
        name: part.reference.clone(),
        what,
        place: place(b, n),
    };
    let mut all = Vec::new();
    for (b, n) in found.both {
        let names: BTreeSet<&str> = [&old[b], &new[n]]
            .iter()
            .flat_map(|p| p.fields.iter().map(|(k, _)| k.as_str()))
            .collect();
        let what = what_changed(&fields(&old[b], &names), &fields(&new[n], &names));
        if !what.is_empty() {
            all.push(one(How::Changed, &new[n], what, Some(&old[b]), Some(&new[n])));
        }
    }
    all.extend(
        found
            .removed
            .iter()
            .map(|&b| one(How::Removed, &old[b], String::new(), Some(&old[b]), None)),
    );
    all.extend(
        found
            .added
            .iter()
            .map(|&n| one(How::Added, &new[n], String::new(), None, Some(&new[n]))),
    );
    all.extend(nets::of_parts(&old, &new));
    in_order(all)
}

/// The reference, value and footprint, whether it is fitted, then each field that either version has, by name.
fn fields(part: &Part, names: &BTreeSet<&str>) -> Vec<Field> {
    let own: HashMap<&str, &str> = part.fields.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let fitted = if part.do_not_fit { "no" } else { "yes" };
    let mut all = vec![
        Field::Value("reference".into(), part.reference.clone()),
        Field::Value("value".into(), part.value.clone()),
        Field::Value("footprint".into(), part.footprint.clone()),
        Field::Value("fitted".into(), fitted.to_owned()),
    ];
    for name in names {
        let value = own.get(name).copied().unwrap_or_default().to_owned();
        all.push(Field::Value(name.to_string().into(), value));
    }
    all
}
