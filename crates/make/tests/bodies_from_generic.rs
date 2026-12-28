//! Bodies that go on from the generic models of KiCad's own footprints, held against those footprints.

use std::{collections::BTreeMap, fs, path::Path};

use ecad_make::body::{Built, check, from_generic};
use ecad_parts::plain_layers;
use ecad_render::three::generic;

#[test]
#[ignore = "needs KiCad's libraries"]
fn generic_models_go_on_as_bodies_that_fit() {
    let folder = Path::new("/Applications/KiCad/KiCad.app/Contents/SharedSupport/footprints");
    let layers = plain_layers();
    // For each family: how many there are, those that can't be built, those that don't fit, and an example.
    let mut found: BTreeMap<&str, (usize, usize, usize, String)> = BTreeMap::new();
    for library in fs::read_dir(folder).unwrap().flatten() {
        let library = library.path();
        let name = library.file_stem().unwrap().to_string_lossy().into_owned();
        for file in fs::read_dir(&library).into_iter().flatten().flatten() {
            let Ok(read) = ecad_kicad::load_footprint(&file.path(), &layers) else {
                continue;
            };
            let mut footprint = read.footprint;
            let own = file.path().file_stem().unwrap().to_string_lossy().into_owned();
            footprint.library = format!("{name}:{own}").into();
            let Some(generic) = generic(&footprint, &layers) else {
                continue;
            };
            let body = from_generic(&generic, &footprint, &layers);
            let line = found.entry(generic.family.name()).or_default();
            line.0 += 1;
            match Built::of(&body, &footprint) {
                Err(why) => {
                    line.1 += 1;
                    line.3 = format!("{own}: {why}");
                }
                Ok(built) => {
                    if let Err(wrong) = check(&body, &built, &footprint, &layers) {
                        line.2 += 1;
                        if line.1 == 0 {
                            line.3 = format!("{own}: {}", wrong.join(" | "));
                        }
                    }
                }
            }
        }
    }
    for (family, (all, unbuilt, unfit, example)) in &found {
        println!("{family}: {all}, {unbuilt} can't be built, {unfit} don't fit. {example:.300}");
    }
    let sum = |of: fn(&(usize, usize, usize, String)) -> usize| found.values().map(of).sum::<usize>();
    let (all, unbuilt, unfit) = (sum(|f| f.0), sum(|f| f.1), sum(|f| f.2));
    println!("All: {all}, {unbuilt} can't be built, {unfit} don't fit.");
    assert!(unbuilt * 200 < all, "{unbuilt} of {all} can't be built");
    assert!(unfit * 10 < all * 4, "{unfit} of {all} don't fit");
}
