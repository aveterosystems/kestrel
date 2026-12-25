//! Which files of a zip are symbols, footprints and 3D models, and which of them belong together.

use std::path::Path;

use ecad_kicad::parse_symbols;
use ecad_model::SymbolDef;

use super::zip::Archive;
use super::{Supplied, SuppliedFootprint, SuppliedModel, plain};

/// The most symbols that are taken from one file. A part has one or a few.
const MOST: usize = 200;

/// Reads what is of use. A file that cannot be read only matters when there is no other of its kind.
pub(super) fn sorted(mut zip: Archive) -> Result<Supplied, String> {
    let names: Vec<String> = zip.entries.iter().map(|entry| entry.name.clone()).collect();
    let (mut symbols, mut footprints, mut models) = (vec![], vec![], vec![]);
    let mut problem = None;
    for (n, name) in names.iter().enumerate() {
        let (stem, end) = file_of(name);
        // Macs put notes of their own beside every file.
        if stem.starts_with("._") {
            continue;
        }
        match &*end {
            "kicad_sym" => match parse_symbols(zip.read(n)?, Path::new(name)) {
                Ok(read) => {
                    let few = 0..read.symbols.len().min(MOST);
                    let whole = few.filter_map(|n| read.with_text(n).ok());
                    symbols.extend(whole);
                }
                Err(why) => problem = Some(format!("The symbol could not be read: {why}")),
            },
            "kicad_mod" => {
                let text = zip.read(n)?;
                footprints.push(SuppliedFootprint {
                    name: plain(stem),
                    version: super::footprint::version(&text),
                    text,
                });
            }
            "step" | "stp" => models.push(SuppliedModel {
                name: format!("{}.step", plain(stem)),
                data: zip.read(n)?.into(),
            }),
            "lib" | "dcm" => {
                let old = "It only has a symbol for KiCad 5 or older. Ask the site for one for KiCad 6 or later.";
                problem.get_or_insert(old.into());
            }
            _ => {}
        }
    }
    newest(&mut symbols, |symbol| &symbol.id, version);
    newest(
        &mut footprints,
        |footprint| &footprint.name,
        |footprint| footprint.version,
    );
    newest(&mut models, |model| &model.name, |_| 0);
    if symbols.is_empty() {
        return Err(problem.unwrap_or_else(|| "There is no part for KiCad in this zip.".into()));
    }
    Ok(Supplied {
        symbols,
        footprints,
        models,
    })
}

fn version(symbol: &SymbolDef) -> u32 {
    symbol.written.as_ref().map_or(0, |written| written.version)
}

/// Sites put in the same thing for several versions of KiCad. Only the newest of each name stays, in its first place.
fn newest<T>(all: &mut Vec<T>, name: impl Fn(&T) -> &str, version: impl Fn(&T) -> u32) {
    let short = |one: &T| {
        let name = name(one);
        name.split_once(':').map_or(name, |(_, name)| name).to_lowercase()
    };
    let mut kept: Vec<T> = vec![];
    for one in all.drain(..) {
        match kept.iter_mut().find(|other| short(other) == short(&one)) {
            Some(other) if version(&one) > version(other) => *other = one,
            Some(_) => {}
            None => kept.push(one),
        }
    }
    *all = kept;
}

/// The name of a file without its folders, and its ending in small letters.
fn file_of(path: &str) -> (&str, String) {
    let name = path.rsplit(['/', '\\', ':']).next().unwrap_or(path);
    name.rsplit_once('.')
        .map_or((name, String::new()), |(stem, end)| (stem, end.to_lowercase()))
}

pub(super) fn footprint_for(supplied: &Supplied, symbol: usize) -> Option<usize> {
    let symbol = supplied.symbols.get(symbol)?;
    let named = symbol.properties.iter().find(|property| &*property.name == "Footprint");
    let named = named.map(|property| property.text.text.rsplit(':').next().unwrap_or_default());
    let mut footprints = supplied.footprints.iter();
    let asked = footprints.position(|footprint| named.is_some_and(|named| footprint.name == plain(named)));
    asked.or((!supplied.footprints.is_empty()).then_some(0))
}

/// The 3D model that a footprint means by `path`, or the one that is called like the footprint, or the only one.
pub(super) fn model_for<'a>(
    models: &'a [SuppliedModel],
    path: Option<&str>,
    footprint: &str,
) -> Option<&'a SuppliedModel> {
    let called = |name: &str| {
        let name = format!("{}.step", plain(name));
        models.iter().find(move |model| model.name.eq_ignore_ascii_case(&name))
    };
    let only = || models.first().filter(|_| models.len() == 1);
    path.and_then(|path| called(file_of(path).0))
        .or_else(|| called(footprint))
        .or_else(only)
}
