//! Texts against the strokes in KiCad's drawings.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use ecad_kicad::LoadedBoard;
use ecad_model::*;

use crate::common::{files, off_by, svg_texts};
use crate::compare;
use crate::layer_files::in_file_name;

#[test]
#[ignore = "needs the corpus and KiCad"]
fn texts_are_where_kicad_draws_them() {
    let layers = "F.SilkS,B.SilkS,F.Fab,B.Fab,F.Cu,B.Cu,Cmts.User,Dwgs.User,Edge.Cuts,User.1,User.2,F.CrtYd,B.CrtYd,F.Mask,B.Mask";
    let export = [
        "svg",
        "--mode-multi",
        "--page-size-mode",
        "0",
        "--exclude-drawing-sheet",
        "-l",
        layers,
        "-o",
        "{}/",
    ];
    let (checked, worst) = (AtomicUsize::new(0), AtomicUsize::new(0));
    // The second has a text box, whose lines are not broken here.
    compare(&export, &["c4_motherboard", "topology_mismatch"], |b, f| {
        compare_texts(b, f, &checked, &worst)
    });
    println!("{checked:?} texts, off by up to {worst:?} thousandths of a letter");
}

fn compare_texts(loaded: &LoadedBoard, folder: &Path, checked: &AtomicUsize, worst: &AtomicUsize) -> Vec<String> {
    // KiCad works the text of a dimension out again, always with a full stop and one space.
    let plain = |s: &str| s.replace(',', ".").replace("  ", " ");
    let (board, mut wrong) = (&loaded.board, Vec::new());
    for (n, layer) in board.layers.iter().enumerate() {
        let of_board = board.texts.iter().map(|t| (None, t));
        let of_footprints = board.footprints.iter().flat_map(|f| {
            let own = f.properties.iter().filter_map(|p| p.text.as_ref());
            own.chain(&f.texts).map(move |t| (Some(f), t))
        });
        let on = of_board.chain(of_footprints);
        let on: Vec<_> = on
            .filter(|(_, t)| t.layer.0 as usize == n && t.visible && !t.knockout && t.style.face.is_none())
            .collect();
        let svg = files(&[folder.to_owned()], |f| {
            f == format!("a-{}.svg", in_file_name(layer)) || f == format!("a-{}.svg", layer.name.replace('.', "_"))
        });
        let Some(svg) = svg.first() else { continue };
        let theirs = svg_texts(svg);
        for (f, t) in on {
            let (mut text, mut at) = (t.text.to_string(), t.at);
            if let Some(f) = f {
                at = f.place.apply(at);
                text = text
                    .replace("${REFERENCE}", f.reference())
                    .replace("${VALUE}", f.value());
            }
            if text.contains("${") || text.contains('\n') || text.trim().is_empty() || text.ends_with(' ') {
                continue;
            }
            checked.fetch_add(1, Relaxed);
            let same = theirs.iter().filter(|(s, _)| plain(s) == plain(&text));
            let same = same.map(|(_, p)| off_by(p, at, t.angle, &t.style));
            match same.min_by(f64::total_cmp) {
                Some(by) if by < 0.7 => {
                    worst.fetch_max((by * 1000.0) as usize, Relaxed);
                }
                _ => {
                    let there: Vec<_> = theirs
                        .iter()
                        .filter(|(s, _)| *s == text)
                        .map(|(_, p)| Rect::around(p.iter().copied()))
                        .take(2)
                        .collect();
                    wrong.push(format!(
                        "{}: {text:?} at {at:?} {} {:?} but {there:?}",
                        layer.name, t.angle, t.style
                    ));
                }
            }
        }
    }
    wrong
}
