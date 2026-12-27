//! Counts, over the footprint libraries that come with KiCad, whose 3D model is missing and which of those get a
//! generic one.

use std::path::Path;

use super::{tests::layers, *};
use crate::three::parts::Library;

/// Run with `--nocapture` to see the table: footprints, how many of them lack their model, and how many of those get no
/// generic one. `NAMES=<library>` lists the parts of one library, and `NAMES=all` those of every library.
#[test]
#[ignore = "needs KiCad's libraries"]
fn parts_of_kicad_without_a_model() {
    let root = Path::new("/Applications/KiCad/KiCad.app/Contents/SharedSupport/footprints");
    let wanted = std::env::var("NAMES").unwrap_or_default();
    let (models, layers) = (Library::default(), layers());
    let mut table = vec![];
    for folder in root
        .read_dir()
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
    {
        let library = folder.file_stem().unwrap().to_string_lossy().into_owned();
        let [mut all, mut missing, mut plain] = [0; 3];
        for file in folder.read_dir().unwrap().map(|e| e.unwrap().path()) {
            let text = std::fs::read_to_string(&file).unwrap();
            let mut part = ecad_kicad::parse_footprint(text.into(), &file, &layers)
                .unwrap()
                .footprint;
            part.library = format!("{library}:{}", file.file_stem().unwrap().to_string_lossy()).into();
            all += 1;
            if part.models.is_empty() || part.models.iter().any(|m| models.data(&m.path).is_ok()) {
                continue;
            }
            missing += 1;
            let generic = generic(&part, &layers);
            plain += usize::from(generic.is_none());
            if wanted == library || wanted == "all" {
                let said = generic.map(|g| {
                    let [length, width, height] = g.mm();
                    let (family, fit) = (g.family.name(), g.fit);
                    format!(
                        "{family} {length:.1} x {width:.1} x {height:.1}, {:?}, {fit:?}",
                        g.source
                    )
                });
                println!("{}: {}", part.library, said.as_deref().unwrap_or("block"));
            }
        }
        table.push((plain, missing, all, library));
    }
    table.sort_by(|a, b| b.cmp(a));
    for (plain, missing, all, library) in table.iter().filter(|t| t.1 > 0) {
        println!("{library:32} {all:5} {missing:5} {plain:5}");
    }
    let sum = |of: fn(&(usize, usize, usize, String)) -> usize| table.iter().map(of).sum::<usize>();
    println!("{:32} {:5} {:5} {:5}", "All", sum(|t| t.2), sum(|t| t.1), sum(|t| t.0));
}
