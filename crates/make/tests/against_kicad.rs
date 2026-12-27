//! Rebuilds footprints of KiCad's library from the package sizes they were made from, and compares them pad by pad.
//!
//! The sizes come from KiCad's footprint generator:
//!
//! ```sh
//! scripts/corpus.sh
//! python3 -I scripts/package-sizes.py ~/.cache/ecad-corpus/generator > ~/.cache/ecad-corpus/package-sizes.json
//! cargo test --release -p ecad-make --test against_kicad -- --ignored --nocapture
//! ```

use std::{collections::BTreeMap, path::PathBuf};

use ecad_kicad::{KicadFolders, load_footprint};
use ecad_make::footprint::{Limits, Package, make};
use ecad_model::{Footprint, Pad, PadShape, Point, Rect, to_mm};
use ecad_parts::plain_layers;
use serde::Deserialize;

#[derive(Deserialize)]
struct Entry {
    family: String,
    names: Vec<String>,
    package: Option<serde_json::Value>,
    skipped: Option<String>,
}

/// How one family came out.
#[derive(Default)]
struct Family {
    footprints: usize,
    /// With every pad as KiCad has it.
    same: usize,
    pads: usize,
    /// By how much the pads differ at most, in place and in size.
    off: Vec<f64>,
    different: Vec<String>,
    left_out: BTreeMap<String, usize>,
}

/// Pads that differ by less are the same: a hundredth is what the generator rounds to.
const SAME: f64 = 0.0101;

#[test]
#[ignore = "needs KiCad's libraries and the sizes from its footprint generator"]
fn footprints_come_out_as_those_of_kicad() {
    let corpus = std::env::var_os("ECAD_CORPUS").map_or_else(
        || PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cache/ecad-corpus"),
        PathBuf::from,
    );
    let entries = std::fs::read(corpus.join("package-sizes.json")).unwrap();
    let entries: Vec<Entry> = serde_json::from_slice(&entries).unwrap();
    let library = library();
    let mut families = BTreeMap::<String, Family>::new();
    for entry in &entries {
        let family = families.entry(entry.family.clone()).or_default();
        if let Err(why) = compare(entry, &library, family) {
            *family.left_out.entry(why).or_default() += 1;
        }
    }
    for (name, family) in &mut families {
        report(name, family);
    }
    for (name, least) in [
        ("BGA, CSP", 1.),
        ("Chips", 0.97),
        ("DFN, SON", 1.),
        ("LGA and others without leads", 0.9),
        ("QFN", 0.92),
        ("QFP", 1.),
        ("SOIC, SSOP, TSSOP", 1.),
        ("SOT-23 and alike", 0.95),
        ("TSOP", 1.),
    ] {
        let family = &families[name];
        assert!(family.same as f64 >= least * family.footprints as f64, "{name}");
    }
}

fn library() -> BTreeMap<String, PathBuf> {
    let folder = KicadFolders::installed().unwrap().shared.join("footprints");
    let mut all = BTreeMap::new();
    for library in std::fs::read_dir(folder).unwrap().flatten() {
        for file in std::fs::read_dir(library.path()).into_iter().flatten().flatten() {
            if let Some(name) = file
                .file_name()
                .to_str()
                .and_then(|name| name.strip_suffix(".kicad_mod"))
            {
                all.insert(name.to_owned(), file.path());
            }
        }
    }
    all
}

fn compare(entry: &Entry, library: &BTreeMap<String, PathBuf>, family: &mut Family) -> Result<(), String> {
    let found = entry.names.iter().find_map(|name| Some((name, library.get(name)?)));
    let (name, file) = found.ok_or("not in the library by that name")?;
    if let Some(why) = &entry.skipped {
        return Err(why.clone());
    }
    let package = entry.package.clone().ok_or("no sizes")?;
    let package: Package = serde_json::from_value(package).map_err(|error| error.to_string())?;
    let made = make(&package, &Limits::default()).map_err(|error| format!("refused: {error}"))?;
    let theirs = load_footprint(file, &plain_layers()).map_err(|error| error.to_string())?;
    let (ours, theirs) = (pads(&made.read.footprint), pads(&theirs.footprint));
    family.footprints += 1;
    let mut worst: f64 = 0.;
    for (number, pad) in &theirs {
        let off = ours.get(number).map_or(f64::INFINITY, |ours| apart(ours, pad));
        family.pads += 1;
        family.off.push(off);
        worst = worst.max(off);
    }
    if ours.len() != theirs.len() {
        worst = f64::INFINITY;
    }
    match worst <= SAME {
        true => family.same += 1,
        false => family
            .different
            .push(format!("{worst:.3} {name}: {}", first_difference(&ours, &theirs))),
    }
    Ok(())
}

type Pads = BTreeMap<String, [f64; 4]>;

/// Place and size of the pads by their numbers, the largest where several share one.
fn pads(footprint: &Footprint) -> Pads {
    let mut all = Pads::new();
    for pad in footprint.pads.iter().filter(|pad| !pad.number.is_empty()) {
        let figures = figures(pad);
        let known = all.entry(pad.number.to_string()).or_insert(figures);
        if figures[2] * figures[3] > known[2] * known[3] {
            *known = figures;
        }
    }
    all
}

fn figures(pad: &Pad) -> [f64; 4] {
    let turned = (pad.angle.rem_euclid(180.) - 90.).abs() < 1.;
    if let PadShape::Custom { parts, .. } = &pad.shape {
        // The size of these is only that of the point their shape hangs on.
        let mut bounds = Rect::EMPTY;
        for mut part in parts.iter().cloned() {
            let reach = part.width / 2;
            part.kind.each_point(|point| {
                let edge = Point::new(reach, reach);
                bounds = bounds.union(Rect::around([*point - edge, *point + edge]));
            });
        }
        let ([least, most], at) = ([bounds.min, bounds.max], pad.at);
        let middle = [(least.x + most.x) / 2 + at.x, (least.y + most.y) / 2 + at.y];
        return [middle[0], middle[1], most.x - least.x, most.y - least.y].map(to_mm);
    }
    let (width, height) = if turned { (pad.size.1, pad.size.0) } else { pad.size };
    [pad.at.x, pad.at.y, width, height].map(to_mm)
}

fn apart(ours: &[f64; 4], theirs: &[f64; 4]) -> f64 {
    let each = ours.iter().zip(theirs).map(|(ours, theirs)| (ours - theirs).abs());
    each.fold(0., f64::max)
}

fn first_difference(ours: &Pads, theirs: &Pads) -> String {
    let differs = |(number, _): &(&String, &[f64; 4])| match (ours.get(*number), theirs.get(*number)) {
        (Some(ours), Some(theirs)) => apart(ours, theirs) > SAME,
        _ => true,
    };
    let Some((number, _)) = theirs.iter().chain(ours).find(differs) else {
        return String::new();
    };
    format!(
        "pad {number} ours {:.3?} theirs {:.3?}",
        ours.get(number),
        theirs.get(number)
    )
}

fn report(name: &str, family: &mut Family) {
    family.off.sort_by(f64::total_cmp);
    let within = |limit: f64| family.off.iter().filter(|off| **off <= limit).count();
    println!(
        "{name}: {} of {} footprints the same; pads {} of {} the same, {} within 0.05 mm, {} within 0.1 mm",
        family.same,
        family.footprints,
        within(SAME),
        family.pads,
        within(0.0501),
        within(0.1001),
    );
    for (why, count) in &family.left_out {
        println!("    left out {count}: {why}");
    }
    for line in family.different.iter().take(30) {
        println!("    {line}");
    }
}
