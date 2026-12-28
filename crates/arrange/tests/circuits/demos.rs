//! KiCad's demo schematics, taken apart into parts and nets and drawn anew, against what their designers drew. `ONLY` picks
//! sheets by parts of their names, and with `QUICK` there are figures alone, without the check against KiCad.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use ecad_arrange::{Figures, Join, NewPart, Pin, Request, figures};
use ecad_kicad::load_schematic;
use ecad_model::{PinKind, Schematic, to_mm};
use ecad_nets::{Item, Nets, Page, pins, property, stacked};

use crate::common::{Folder, corpus};
use crate::read_back::{asked, draw, ours, picture, save, theirs};

/// The parts and nets of one use of a sheet. `None` if a part has other units elsewhere, as those can't be left out.
fn taken_apart(schematic: &Schematic, nets: &Nets, instance: usize) -> Option<Request> {
    let page = Page::new(schematic, instance)?;
    let sheet = page.sheet();
    let mut request = Request::default();
    let mut units: HashMap<Arc<str>, BTreeSet<u32>> = HashMap::new();
    let is_part = |n: usize| {
        let def = sheet.symbols[n].def.map(|d| &sheet.library[d]);
        // Older demos have symbols of supplies that only their references tell from parts.
        def.is_some_and(|def| !def.power && !page.reference(&sheet.symbols[n]).starts_with('#'))
            && pins(sheet, &sheet.symbols[n], page.unit(&sheet.symbols[n]))
                .next()
                .is_some()
    };
    for (n, symbol) in sheet.symbols.iter().enumerate() {
        let def = sheet.library.get(symbol.def?)?;
        if def.power {
            request.power.push(def.clone());
        } else if is_part(n) {
            let reference: Arc<str> = page.reference(symbol).into();
            if units.entry(reference.clone()).or_default().is_empty() {
                request.parts.push(NewPart {
                    value: property(&symbol.properties, "Value").map(Into::into),
                    ..NewPart::new(def.clone(), &reference)
                });
            }
            units.get_mut(&reference)?.insert(page.unit(symbol));
        }
    }
    let whole = |part: &NewPart| {
        let all: BTreeSet<u32> = part.def.units.iter().map(|u| u.unit).filter(|&u| u > 0).collect();
        all.len() <= 1 || units[&part.reference] == all
    };
    if !request.parts.iter().all(whole) {
        return None;
    }
    let name = |item: Item| {
        let Item::Pin(n, k) = item else { return None };
        let symbol = &sheet.symbols[n as usize];
        let pin = pins(sheet, symbol, page.unit(symbol)).nth(k as usize)?;
        let part = page.reference(symbol).into();
        (is_part(n as usize) && pin.kind != PinKind::NoConnect).then(|| Pin {
            part,
            number: pin.number.clone(),
        })
    };
    for net in nets.all() {
        let items = nets.items(net).iter().filter(|(on, _)| *on as usize == instance);
        let pins: Vec<Pin> = items.clone().filter_map(|&(_, item)| name(item)).collect();
        let is_named = items.clone().any(|(_, item)| match item {
            Item::Label(_) => true,
            Item::Pin(n, _) => sheet.symbols[*n as usize].def.is_some_and(|d| sheet.library[d].power),
            _ => false,
        });
        let name = nets.name(net).rsplit('/').next().filter(|_| is_named).map(Into::into);
        if !pins.is_empty() {
            request.nets.push(Join {
                name,
                pins,
                everywhere: false,
            });
        }
    }
    Some(request)
}

pub fn row(name: &str, figures: &Figures) -> String {
    let named = figures.by_label + figures.joins;
    let share = 100.0 * figures.by_label as f64 / named.max(1) as f64;
    format!(
        "| {name} | {} | {:.0} | {} | {} | {share:.0} % |",
        figures.crossings,
        to_mm(figures.wire_length),
        figures.bends,
        figures.overlaps
    )
}

pub fn sheets() -> Vec<PathBuf> {
    let mut all = Vec::new();
    let mut open = vec![corpus().join("demos")];
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(folder).unwrap().flatten().map(|e| e.path()) {
            if entry.is_dir() {
                open.push(entry);
            } else if entry.extension().is_some_and(|e| e == "kicad_sch") && entry.with_extension("kicad_pro").exists()
            {
                all.push(entry);
            }
        }
    }
    all.sort();
    all
}

#[test]
#[ignore = "needs KiCad and its demo projects"]
fn demos_are_drawn_anew() {
    let only = std::env::var("ONLY").unwrap_or_default();
    let mut wrong = Vec::new();
    println!("| Sheet | Crossings | Wire, mm | Bends | Overlaps | By label |");
    for path in sheets() {
        let Ok(loaded) = load_schematic(&path) else { continue };
        let nets = Nets::build(&loaded.schematic);
        let mut seen = BTreeSet::new();
        for (n, instance) in loaded
            .schematic
            .instances
            .iter()
            .enumerate()
            .filter(|(_, i)| seen.insert(i.sheet))
        {
            let file = &loaded.schematic.sheets[instance.sheet].file;
            let name = format!("{}-{}", stem(&path), stem(Path::new(&**file)));
            let Some(request) = taken_apart(&loaded.schematic, &nets, n) else {
                continue;
            };
            if request.parts.len() < 5 || !only.split(',').any(|only| name.contains(only)) {
                continue;
            }
            if let Err(why) = draw_anew(&name, &request, &figures(&loaded.schematic, &nets, n)) {
                println!("{name}: {why}");
                // Some designers joined two supplies on purpose, and that isn't done for anybody who only names pins.
                if !why.starts_with("That would join") {
                    wrong.push(name);
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

pub fn stem(path: &Path) -> String {
    path.file_stem().unwrap().to_string_lossy().into_owned()
}

fn draw_anew(name: &str, request: &Request, theirs_were: &Figures) -> Result<(), String> {
    let folder = Folder::new(name);
    let start = Instant::now();
    let (loaded, drawing) = draw(&folder, request)?;
    let time = start.elapsed();
    println!(
        "{}",
        row(&format!("{name}, {} parts", request.parts.len()), theirs_were)
    );
    println!("{} {time:.1?}", row("drawn anew", &drawing.figures));
    if std::env::var_os("QUICK").is_some() {
        return Ok(());
    }
    let path = save(&loaded, &drawing);
    picture(name, &path);
    let wanted = asked(request);
    let stacked_out = |set: &BTreeSet<String>| -> BTreeSet<String> {
        let pads = set.iter().flat_map(|pin| {
            let (part, number) = pin.split_once('.').unwrap();
            let numbers = stacked(number).unwrap_or_else(|| vec![number.to_owned()]);
            numbers.into_iter().map(move |number| format!("{part}.{number}"))
        });
        pads.collect()
    };
    let wanted: BTreeSet<_> = wanted.iter().map(stacked_out).filter(|set| set.len() > 1).collect();
    let ours = ours(&drawing.schematic);
    if ours != wanted {
        let other: Vec<_> = ours.symmetric_difference(&wanted).collect();
        return Err(format!("The nets are not those asked for: {other:?}"));
    }
    let kicads: BTreeSet<_> = theirs(&path).into_values().filter(|set| set.len() > 1).collect();
    if kicads != wanted {
        return Err("KiCad finds other nets.".into());
    }
    Ok(())
}
