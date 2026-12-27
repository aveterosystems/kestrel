//! Bodies against sizes and volumes worked out by hand, and each refusal beside what is just right.

use std::path::Path;

use ecad_model::Footprint;
use ecad_parts::plain_layers;
use glam::DVec3;

use super::*;

/// Two pads 5 mm apart with holes of 1 mm, a body of 10 × 6 mm drawn around them and a courtyard 0.25 mm around that.
fn two_pads() -> Footprint {
    let pad = |number: &str, x: f64| {
        format!("(pad \"{number}\" thru_hole circle (at {x} 0) (size 1.8 1.8) (drill 1) (layers \"*.Cu\" \"*.Mask\"))")
    };
    let rect = |layer: &str, x: f64, y: f64| {
        format!(
            "(fp_rect (start -{x} -{y}) (end {x} {y}) (stroke (width 0.1) (type solid)) (fill none) (layer \"{layer}\"))"
        )
    };
    let text = format!(
        "(footprint \"Two\" (version 20260206) (generator \"test\") (layer \"F.Cu\") {} {} {} {})",
        rect("F.Fab", 5.0, 3.0),
        rect("F.CrtYd", 5.25, 3.25),
        pad("1", -2.5),
        pad("2", 2.5)
    );
    let read = ecad_kicad::parse_footprint(text.into_bytes(), Path::new("Two.kicad_mod"), &plain_layers()).unwrap();
    read.footprint
}

const GOOD: &str = "[1] X datasheet, page 3
total 10±0.1,6,8 [1]
box black at 0,0,0 size 10,6,8 [1]
pins metal straight size 0.6,0.6 below 3.5 up 1 [1]";

fn built(text: &str) -> Result<(Body, Built, Checked), String> {
    let body = Body::read(text)?;
    let footprint = two_pads();
    let built = Built::of(&body, &footprint)?;
    let checked = check(&body, &built, &footprint, &plain_layers()).map_err(|all| all.join("\n"))?;
    Ok((body, built, checked))
}

#[test]
fn a_solid_that_is_wrong_is_said_once_for_all_of_its_cuts() {
    let wrong = Body::read("[1] user\nbox black at 0,0,0 size 1,2 [1]\ncut box at 0,0,0 size 1,1,1 [1]").unwrap_err();
    assert_eq!(wrong, "Line 2: Write “size 5,3,2”.");
}

fn refused(text: &str) -> String {
    built(text).map(|_| ()).expect_err(text)
}

/// What the triangles close in, in cubic millimetres.
fn volume(line: &str) -> f64 {
    let body = Body::read(&format!("[1] user\n{line}")).unwrap();
    let built = Built::of(&body, &two_pads()).unwrap();
    let piece = &built.pieces[0];
    let of = |t: &shaping::Triangle| t.at[0].dot(t.at[1].cross(t.at[2])) / 6.0;
    piece.triangles.iter().map(of).sum::<f64>() * piece.copies.len() as f64
}

fn is_near(is: f64, wanted: f64) {
    assert!((is - wanted).abs() < 1e-3 * wanted.max(1.0), "{is} for {wanted}");
}

#[test]
fn every_shape_closes_in_what_it_should() {
    is_near(volume("box black at 1,2,3 size 5,3,2 [1]"), 30.0);
    // A chamfer all round the top takes a prism off each side, which overlap at the corners.
    is_near(
        volume("box black at 0,0,0 size 5,3,2 chamfer 0.5 [1]"),
        30.0 - (0.5 * 0.5 * 8.0 - 4.0 / 3.0 * 0.125),
    );
    let polygon = 24.0 * (std::f64::consts::TAU / 48.0).sin();
    for along in ["x", "y", "z"] {
        let size = match along {
            "x" => "7,4,4",
            "y" => "4,7,4",
            _ => "4,4,7",
        };
        is_near(
            volume(&format!("cylinder white along {along} at 1,1,1 size {size} [1]")),
            polygon * 4.0 * 7.0,
        );
        let outline = format!("outline white along {along} at 1,1,1 long 2 points 0,0 5,0 5,4 4,4 4,1 1,1 1,4 0,4 [1]");
        is_near(volume(&outline), 22.0);
    }
    let round = volume("box black at 0,0,0 size 6,4,2 corners 1 [1]");
    // Its corners together are a shape with 24 sides.
    is_near(round, (20.0 + 12.0 * (std::f64::consts::TAU / 24.0).sin()) * 2.0);
}

#[test]
fn shapes_lie_where_the_footprint_has_them() {
    for (line, low, high) in [
        ("box black at 1,2,3 size 5,3,2 [1]", [-1.5, -3.5, 3.0], [3.5, -0.5, 5.0]),
        (
            "cylinder black along x at 1,2,3 size 5,2,2 [1]",
            [-1.5, -3.0, 3.0],
            [3.5, -1.0, 5.0],
        ),
        (
            "cylinder black along y at 1,2,3 size 2,5,2 [1]",
            [0.0, -4.5, 3.0],
            [2.0, 0.5, 5.0],
        ),
        // Corners are y and z along x, x and z along y, and x and y along z.
        (
            "outline black along x at 1,2,3 long 4 points 0,0 3,0 0,1 [1]",
            [-1.0, -5.0, 3.0],
            [3.0, -2.0, 4.0],
        ),
        (
            "outline black along y at 1,2,3 long 4 points 0,0 3,0 0,1 [1]",
            [1.0, -4.0, 3.0],
            [4.0, 0.0, 4.0],
        ),
        (
            "outline black at 1,2,3 long 4 points 0,0 3,0 0,1 [1]",
            [1.0, -3.0, 3.0],
            [4.0, -2.0, 7.0],
        ),
    ] {
        let body = Body::read(&format!("[1] user\n{line}")).unwrap();
        let [is_low, is_high] = Built::of(&body, &two_pads()).unwrap().reach(|_| true);
        let far = (is_low - DVec3::from(low)).length() + (is_high - DVec3::from(high)).length();
        assert!(far < 1e-4, "{line}: {is_low} {is_high}");
    }
}

#[test]
fn cuts_take_out_what_they_should() {
    let base = "box white at 0,0,0 size 10,6,8 [1]\n";
    let cut = |cut: &str| volume(&format!("{base}cut {cut} [1]"));
    // A pocket, a hole right through, one that ends at a side, and three slots in a row.
    is_near(cut("box at 0,0,4 size 4,2,10"), 480.0 - 32.0);
    is_near(cut("box at 0,0,-1 size 4,2,10"), 480.0 - 64.0);
    is_near(cut("box at 4,0,0 size 2,2,8"), 480.0 - 32.0);
    is_near(cut("box at -3,0,6 size 1,8,4 times 3 by 3,0,0"), 480.0 - 36.0);
    // Two that share a wall, and two that overlap.
    is_near(cut("box at -1,0,6 size 2,2,2 times 2 by 2,0,0"), 480.0 - 16.0);
    is_near(cut("box at -1,0,6 size 2,2,2 times 2 by 1,0,0"), 480.0 - 12.0);
    let polygon = 24.0 * (std::f64::consts::TAU / 48.0).sin();
    is_near(cut("cylinder along y at 0,0,3 size 2,9,2"), 480.0 - polygon * 6.0);
    // A solid in copies is cut in each.
    is_near(
        volume("box white at 0,0,0 size 2,2,2 times 2 by 4,0,0 [1]\ncut box at 0,0,1 size 1,1,1 [1]"),
        14.0,
    );
}

#[test]
fn a_file_has_closed_solids_and_gives_its_lines_back() {
    let text = format!(
        "{GOOD}\ncylinder white along y at 0,0,8 size 2,2,2 round 0.2[2] [1]\n[2] assumed: the */ radius, about Ø 2\n\
         box white at 0,0,8 size 1,1,1 times 2 by 3,0,0 [1]\ncut box at 0,0,8.5 size 0.4,0.4,1 [1]"
    );
    let body = Body::read(&text).unwrap();
    let built = Built::of(&body, &two_pads()).unwrap();
    let file = step(&body, &built, "Two", "Test");
    // Each of the four shapes is one solid, however often it is there, and none is an open surface.
    assert_eq!(file.matches("MANIFOLD_SOLID_BREP").count(), 4);
    assert!(!file.contains("SHELL_BASED_SURFACE_MODEL"));
    let mesh = ecad_step::Model::new(file.as_bytes()).unwrap().mesh(0.01);
    assert_eq!(mesh.failed, 0);
    let highest = mesh
        .pieces
        .iter()
        .flat_map(|p| &p.vertices)
        .map(|v| v.at[2])
        .fold(0.0, f32::max);
    assert!((highest - 10.0).abs() < 1e-3, "{highest}");
    let back = Body::read(&description(file.as_bytes()).unwrap()).unwrap();
    assert_eq!(back.solids, body.solids);
    assert_eq!(description(b"ISO-10303-21;"), None);
}

#[test]
fn lines_are_written_the_way_they_are_read() {
    let text = "[1] G2RL datasheet, page 3
[2] assumed: no radius is given
[3] user
total 28.9-29.1,12.7,15.7 [1]
box black at 1,-2.5,0.3 size 29,12.7[3],15.4 round 0.3[2] corners 1 [1]
cut outline along x at 0,0,1 long 2 points 0,0 1,0 0,1[2] times 3 by 5,0,0 [1]
cylinder green along y at 0,0,3 size 2,4,2 chamfer 0.1 [3]
pins gold gull size 0.4,0.15 out 0.6 foot 0.5 span 6 pads 1 3-5 [1]
pins none pads 2 [2]
over bottom
differs the lever is drawn too
";
    let body = Body::read(text).unwrap();
    assert_eq!(body.to_string(), text);
}

#[test]
fn a_line_that_cant_be_read_is_named_with_the_reason() {
    for (line, why) in [
        ("box black at 0,0,0 size 1,1,1", "no source"),
        ("box black at 0,0,0 size 1,1,1 [7]", "No line gives source [7]"),
        ("box at 0,0,0 size 1,1,1 [1]", "Name a colour"),
        ("box black shiny at 0,0,0 size 1,1,1 [1]", "“shiny”"),
        ("box black at 0,0 size 1,1,1 [1]", "at 0,0,0"),
        ("box black at 0,0,0 size 1,1,x [1]", "“x” isn't a size"),
        ("ball black at 0,0,0 size 1,1,1 [1]", "“ball”"),
        ("cut box at 0,0,0 size 1,1,1 [1]", "no solid above"),
        ("total 1,2 [1]", "length,width,height"),
        ("over front", "“front”"),
        ("[2] the datasheet", "names no page"),
        ("[2] assumed", "needs a reason"),
        (
            "box black at 0,0,0 size 1,1,1 times many by 1,1,1 [1]",
            "times 5 by 2,0,0",
        ),
    ] {
        let wrong = Body::read(&format!("[1] user\n{line}")).unwrap_err();
        assert!(wrong.starts_with("Line 2: ") && wrong.contains(why), "{line}: {wrong}");
    }
}

#[test]
fn shapes_that_cant_be_are_refused() {
    let with = |line: &str| refused(&format!("{GOOD}\n{line} [1]"));
    assert!(with("box white at 0,0,8 size 1,0,1").contains("above 0"));
    assert!(with("box white at 0,0,8 size 1,1,1 chamfer 0.5").contains("too much"));
    assert!(with("box white at 0,0,8 size 1,1,1 chamfer 0.1 round 0.1").contains("not both"));
    assert!(with("outline white at 0,0,8 long 1 points 0,0 1,1 1,0 0,1").contains("crosses itself"));
    assert!(with("box white at 0,0,8 size 1,1,1 times 900 by 1,0,0").contains("600 copies"));
    assert!(with("box white at 0,0,8 size 1,1,1 times 2 by 0,0,0").contains("lie in each other"));
    assert!(with("box white at 0,0,8 size 1,1,1 [1]\ncut box at 0,0,7 size 3,3,3").contains("nothing of it"));
}

#[test]
fn a_body_that_fits_passes_and_each_fault_is_named() {
    let (_, _, checked) = built(GOOD).unwrap();
    assert_eq!(checked.notes, Vec::<String>::new());
    let is: Vec<f64> = checked.totals.iter().map(|(_, is)| *is).collect();
    assert!(
        is.iter()
            .zip([10.0, 6.0, 8.0])
            .all(|(is, wanted)| (is - wanted).abs() < 1e-4)
    );
    let changed = |from: &str, to: &str| {
        assert!(GOOD.contains(from));
        refused(&GOOD.replace(from, to))
    };
    assert!(changed("total 10±0.1,6,8 [1]", "").contains("There's no overall size"));
    assert!(
        changed("0.1,6,8", "0.1,6,9")
            .contains("The total height is 8.00 mm above the board, and the drawing gives 9 mm")
    );
    assert!(changed("pins metal", "pins black").contains("Pins can't be black"));
    assert!(changed("size 0.6,0.6", "size 0.8,0.8").contains("0.8 mm doesn't fit the hole of 1 mm in pad 1"));
    assert!(
        changed(
            "straight size 0.6,0.6 below 3.5 up 1",
            "straight size 0.6 below 3.5 up 1 pads 1"
        )
        .contains("No pins for pad 2")
    );
    assert!(changed("up 1 [1]", "up 1 pads 1 7 [1]").contains("no pad 7"));
    assert!(
        changed("straight size 0.6,0.6 below 3.5 up 1", "flat size 0.6,1,0.1 span 20")
            .contains("Only 0 % of the foot at pad 1")
    );
    let body = "box black at 0,0,0 size 10,6,8 [1]";
    let moved = changed(body, "box black at 0.4,0,0 size 10,6,8 [1]");
    assert!(
        moved.contains("x -4.60 to 5.40") && moved.contains("the footprint draws x -5.00 to 5.00"),
        "{moved}"
    );
    assert!(
        moved.contains("out of the courtyard by 0.15 mm at the right"),
        "{moved}"
    );
    let more = |line: &str| refused(&format!("{}\n{line} [1]", GOOD.replace("0.1,6,8", "0.1,6,8-12")));
    assert!(more("box white at 0,0,9 size 1,1,1").contains("floats: it takes x -0.50 to 0.50"));
    assert!(more("box white at 0,0,3 size 1,1,1").contains("wholly inside solid 1, a black box"));
    assert!(more("box white at 0,2,-1 size 1,1,2").contains("goes 1.00 mm into the board"));
}

#[test]
fn what_differs_with_a_reason_and_what_goes_over_the_edge_passes() {
    let long = GOOD
        .replace("10±0.1,6,8", "10,8,8")
        .replace("0,0,0 size 10,6,8", "0,1,0 size 10,8,8");
    let wrong = refused(&long);
    assert!(
        wrong.contains("differs") && wrong.contains("1.75 mm at the bottom"),
        "{wrong}"
    );
    let right = format!("{long}\nover bottom\ndiffers the lever isn't drawn");
    let (_, _, checked) = built(&right).unwrap();
    assert!(
        checked.notes[0].ends_with("the lever isn't drawn"),
        "{:?}",
        checked.notes
    );
}

#[test]
fn bent_pins_stand_on_the_pads_of_an_soic() {
    let package = serde_json::json!({
        "style": "gull_wing", "body": ["3.9", "4.9"], "sides": [4, 0, 4, 0], "pitch": 1.27,
        "span": ["5.8-6.2", "5.8-6.2"], "lead_length": "0.4-1.27", "lead_width": "0.31-0.51",
    });
    let package = serde_json::from_value(package).unwrap();
    let made = crate::footprint::make(&package, &crate::footprint::Limits::default()).unwrap();
    let footprint = &made.read.footprint;
    let text = "[1] JEDEC MS-012, page 1
total 5.8-6.2,4.9,1.35-1.75 [1]
box black at 0,0,0.15 size 3.9,4.9,1.5 chamfer 0.2 [1]
pins gull size 0.4,0.2 out 0.7 foot 0.8 span 6 [1]";
    let check = |text: &str| {
        let body = Body::read(text).unwrap();
        let built = Built::of(&body, footprint)?;
        check(&body, &built, footprint, &plain_layers())
            .map(|_| built)
            .map_err(|all| all.join("\n"))
    };
    let built = check(text).unwrap();
    // One shape for each side, each four times.
    let copies: Vec<usize> = built.pieces.iter().map(|piece| piece.copies.len()).collect();
    assert_eq!(copies, [1, 4, 4]);
    let [low, high] = built.reach(|piece| piece.is_pin());
    assert!((high.x - 3.0).abs() < 1e-6 && (low.x + 3.0).abs() < 1e-6 && low.z.abs() < 1e-6);
    check(&text.replace("gull", "j").replace("total 5.8-6.2", "total 6")).unwrap();
    assert!(
        check(&text.replace("out 0.7", "out 2"))
            .unwrap_err()
            .contains("doesn't touch the body")
    );
    assert!(
        check(&text.replace("span 6", "span 5"))
            .unwrap_err()
            .contains("no room beside a body 3.90 mm wide")
    );
}

#[test]
fn a_picture_shows_the_body_from_four_sides() {
    let (_, built, _) = built(GOOD).unwrap();
    let picture = picture(&built, &two_pads()).unwrap();
    let mut read = png::Decoder::new(std::io::Cursor::new(&picture.png))
        .read_info()
        .unwrap();
    let mut dots = vec![0; read.output_buffer_size().unwrap()];
    let info = read.next_frame(&mut dots).unwrap();
    assert_eq!((info.width, info.height), (1040, 800));
    // The body is dark in the middle of each side, and the corners of each are empty.
    let dot = |x: usize, y: usize| dots[(y * 1040 + x) * 3];
    for (x, y) in [(260, 150), (780, 150), (260, 600), (780, 600)] {
        assert!(dot(x, y) < 90, "{x}, {y}: {}", dot(x, y));
    }
    assert_eq!(dot(2, 2), 255);
}

#[test]
fn a_footprint_says_what_it_asks_of_a_body() {
    let text = facts(&two_pads(), &plain_layers());
    assert!(
        text.starts_with("Pads, as number at x,y size x,y: 1 at -2.5,0 size 1.8,1.8 hole 1,1; 2 at 2.5,0"),
        "{text}"
    );
    assert!(text.contains("Body drawn: x -5.00 to 5.00, y -3.00 to 3.00."), "{text}");
    assert!(text.contains("Courtyard: x -5.25 to 5.25"), "{text}");
}

#[test]
fn a_generic_model_goes_on_as_lines_that_pass() {
    let folder = Path::new("/Applications/KiCad/KiCad.app/Contents/SharedSupport/footprints");
    let path = folder.join("Relay_THT.pretty/Relay_SPDT_Omron_G2RL-1.kicad_mod");
    let layers = plain_layers();
    // Without KiCad there is nothing to try it on.
    let Ok(read) = ecad_kicad::load_footprint(&path, &layers) else {
        return;
    };
    let mut footprint = read.footprint;
    footprint.library = "Relay_THT:Relay_SPDT_Omron_G2RL-1".into();
    let generic = ecad_render::three::generic(&footprint, &layers).unwrap();
    let body = from_generic(&generic, &footprint, &layers);
    assert!(body.pins.iter().all(|pins| pins.material == Material::Metal));
    let again = Body::read(&body.to_string()).unwrap();
    assert_eq!(again.to_string(), body.to_string());
    let built = Built::of(&body, &footprint).unwrap();
    check(&body, &built, &footprint, &layers).unwrap_or_else(|wrong| panic!("{wrong:?}\n{body}"));
}
