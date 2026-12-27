//! Where the texts of dimensions stand and what they say, against the places KiCad saved.

use ecad_model::*;

use crate::common::{corpus, files};

#[test]
#[ignore = "needs the corpus"]
fn texts_of_dimensions_are_where_kicad_saved_them() {
    let (mut checked, mut wrong) = (0, Vec::new());
    for path in files(&[corpus()], |name| name.ends_with(".kicad_pcb")) {
        let Ok(loaded) = ecad_kicad::load_board(&path) else {
            continue;
        };
        for saved in loaded.board.dimensions.values() {
            let mut settled = saved.clone();
            ecad_dimension::settle(&mut settled, DimensionUnit::Millimetres);
            let (Some(old), Some(new)) = (&saved.text, &settled.text) else {
                continue;
            };
            checked += 1;
            // Older versions put one space more and the comma of whoever saved it, and KiCad does so for "automatic".
            let words = |text: &Text| text.text.replace("  ", " ").replace(',', ".");
            let same_words = saved.value.unit.is_none() || words(old) == words(new);
            let turned = (old.angle - new.angle + 180.0).rem_euclid(360.0) - 180.0;
            if !same_words || old.at.distance(new.at) > 1_000.0 || turned.abs() > 0.01 {
                wrong.push(format!("{}: {:?} {old:?}\n{new:?}", path.display(), saved.kind));
            }
        }
    }
    println!("{checked} dimensions");
    assert!(
        checked > 100 && wrong.is_empty(),
        "{} of {checked}\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
