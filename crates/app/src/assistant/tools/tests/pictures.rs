//! The picture that the agent looks at, held against where things are on the board.

use std::{collections::HashMap, sync::Arc};

use ecad_assist::Tools;
use ecad_model::{Footprint, LayerId, LayerKind, Point, Rect, Shape, Side, Track, TrackShape, to_mm};
use ecad_pdf::CopperLook;
use gpui::TestAppContext;
use serde_json::json;

use super::{
    super::{
        copper_picture::{changed, plane},
        picture::{ROOM, piece, program},
    },
    circuits::empty,
    figure_before, tools, tools_for,
};
use crate::{design::open::open_design, parts::tests::Project};

#[gpui::test]
fn a_picture_of_the_board_has_each_place_where_it_says(cx: &mut TestAppContext) {
    let (reader, known, _) = tools(cx);
    let board = &known.design.board;
    let look = |given| {
        let answer = reader.answer("look_at", &given).unwrap();
        let mut png = png::Decoder::new(std::io::Cursor::new(&answer.pictures[0]))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; png.output_buffer_size().unwrap()];
        let wide = png.next_frame(&mut pixels).unwrap().width as usize;
        let from = |axis: &str| -> f64 {
            let words = answer.text.split(&format!("{axis} ")).nth(1).unwrap();
            words.split(' ').next().unwrap().parse().unwrap()
        };
        let (dots, left, top) = (figure_before(&answer.text, " dots"), from("x"), from("y"));
        move |at: Point| {
            let place = |at, from: f64| ((to_mm(at) - from) * dots).round() as usize;
            let start = (place(at.y, top) * wide + place(at.x, left)) * 3;
            [pixels[start], pixels[start + 1], pixels[start + 2]]
        }
    };
    // The whole board, by one of its edges, and one part, by the middle of a pad.
    let is_edge = |shape: &Shape| board.layers[shape.layer.0 as usize].kind == LayerKind::Edge;
    let edges = (0..board.shapes.len()).filter(|at| is_edge(&board.shapes[*at]));
    let round = edges.map(|at| ecad_edit::body(board, ecad_edit::Item::Shape(at as u32)));
    let round = round.reduce(Rect::union).unwrap();
    let whole = look(json!({ "of": "top" }));
    let is_red = |across: i64| {
        let [red, green, blue] = whole(Point::new(
            round.min.x + across,
            i64::midpoint(round.min.y, round.max.y),
        ));
        red > 180 && green < 120 && blue < 120
    };
    assert!((0..150_000).step_by(10_000).any(is_red) && !is_red(-200_000) && !is_red(400_000));
    let part = &board.footprints[known.part("C1").unwrap()];
    let side = if part.side == Side::Bottom { "bottom" } else { "top" };
    let close = look(json!({ "of": side, "parts": ["C1"] }));
    // Its other pad has a via in the middle.
    assert_eq!(close(part.place.apply(part.pads[0].at)), [255, 199, 128]);
    let refused = |given| reader.answer("look_at", &given).unwrap_err();
    assert!(refused(json!({ "of": "top", "parts": ["U99"] })).contains("U99"));
    assert!(refused(json!({ "of": "side" })).starts_with("Say what to look at"));
    let sheet = reader
        .answer("look_at", &json!({ "of": "schematic", "parts": ["U1"] }))
        .unwrap();
    assert!(sheet.text.starts_with("Page ") && sheet.pictures.len() == 1);
}

#[gpui::test]
fn a_board_without_a_schematic_says_so_instead_of_showing_an_empty_page(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (reader, ..) = tools_for(open_design(&empty(&folder)).unwrap(), cx);
    let said = reader.answer("look_at", &json!({ "of": "schematic" })).unwrap_err();
    assert!(said.starts_with("There's no schematic."), "{said}");
}

/// How wide a picture is, and the colours of its dots one after the other.
fn dots(png: &[u8]) -> (usize, Vec<[u8; 3]>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(png::Transformations::ALPHA | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let frame = reader.next_frame(&mut pixels).unwrap();
    let dots = pixels.as_chunks::<4>().0.iter().map(|dot| [dot[0], dot[1], dot[2]]);
    (frame.width as usize, dots.collect())
}

#[gpui::test]
fn the_copper_has_the_colours_of_its_nets_where_they_are(cx: &mut TestAppContext) {
    let (reader, known, _) = tools(cx);
    let board = &known.design.board;
    let answer = reader.answer("look_at", &json!({ "of": "copper" })).unwrap();
    assert!(answer.text.starts_with("F.Cu, then "), "{}", answer.text);
    let nets = answer.text.split("Nets: ").nth(1).unwrap();
    let red = nets.split(" red,").next().unwrap();

    let piece = piece(&known, &[]).unwrap().grown(ROOM);
    let look = CopperLook {
        layer: LayerId(0),
        piece,
        colours: &HashMap::new(),
        others: [0.0; 4],
        open: &[],
        painted: &[],
        options: ecad_fab::Options::new("", program()),
    };
    let whole = look.whole();
    let (wide, dots) = dots(&answer.pictures[0]);
    let scale = wide as f64 / (whole.max.x - whole.min.x) as f64;
    let at = |place: Point| {
        let [x, y] = [place.x - whole.min.x, place.y - whole.min.y].map(|at| (at as f64 * scale) as usize);
        dots[y * wide + x]
    };
    let tracks = board.tracks.iter().filter(|track| track.layer == LayerId(0));
    let own = tracks.filter(|track| known.design.net_name(track.net) == red);
    let middles: Vec<Point> = own
        .map(|track| match track.shape {
            TrackShape::Line { start, end } => Point::new(i64::midpoint(start.x, end.x), i64::midpoint(start.y, end.y)),
            TrackShape::Arc(arc) => arc.mid,
        })
        .collect();
    let is_red = |place: &&Point| matches!(at(**place), [170..=255, 0..=60, 0..=60]);
    // Letters lie over some of them.
    let count = middles.iter().filter(is_red).count();
    assert!(count * 3 > middles.len() * 2, "{count} of {} for {red}", middles.len());
}

#[gpui::test]
fn an_inner_layer_of_one_net_is_named_and_not_shown(cx: &mut TestAppContext) {
    let (reader, known, _) = tools(cx);
    let board = &known.design.board;
    let (inner, net) = board
        .copper()
        .find_map(|layer| Some((layer, plane(board, layer)?)))
        .unwrap();
    let name = &board.layers[inner.0 as usize].name;
    let all = reader.answer("look_at", &json!({ "of": "copper" })).unwrap();
    let words = format!("{name} isn't shown: it's all {}.", known.design.net_name(net));
    assert!(all.text.contains(&words), "{}", all.text);
    let alone = reader
        .answer("look_at", &json!({ "of": "copper", "layer": &**name }))
        .unwrap();
    assert!(alone.pictures.len() == 1 && alone.text.starts_with(&**name));

    let mut crossed = board.clone();
    let track = Track {
        layer: inner,
        ..crossed.tracks[0]
    };
    Arc::make_mut(&mut crossed.tracks).push(track);
    assert_eq!(plane(&crossed, inner), None);
    assert_eq!(plane(board, LayerId(0)), None);
}

#[gpui::test]
fn heat_comes_with_a_picture_of_the_warmest_layer(cx: &mut TestAppContext) {
    let (reader, ..) = tools(cx);
    let answer = reader.answer("simulate", &json!({ "what": "heat" })).unwrap();
    let key = "The pictures show the temperature in °C on ";
    assert!(
        answer.text.contains(key) && !answer.text.contains(", then "),
        "{}",
        answer.text
    );
    assert_eq!(answer.pictures.len(), 1);
    // The coldest and the warmest colour that the key names are both on it somewhere.
    let all: Vec<[u8; 3]> = answer.pictures.iter().flat_map(|png| dots(png).1).collect();
    let near = |[r, g, b]: [u8; 3]| {
        let is_near = |dot: &&[u8; 3]| dot[0].abs_diff(r) < 24 && dot[1].abs_diff(g) < 24 && dot[2].abs_diff(b) < 24;
        all.iter().filter(is_near).count()
    };
    assert!(near([0x1b, 0x3a, 0x6e]) > 25 && near([0xfc, 0xd4, 0x6e]) > 2);
}

#[gpui::test]
fn after_an_action_only_the_layers_it_changed_are_shown(cx: &mut TestAppContext) {
    let (_, known, _) = tools(cx);
    let before = &known.design.board;
    assert_eq!(changed(before, before), []);
    let bottom = before.copper().last().unwrap();
    let mut after = before.clone();
    let track = Track {
        layer: bottom,
        ..after.tracks[0]
    };
    Arc::make_mut(&mut after.tracks).push(track);
    assert_eq!(changed(before, &after), [bottom]);

    let mut moved = before.clone();
    let parts = Arc::make_mut(&mut moved.footprints);
    let is_on_one_side = |part: &Arc<Footprint>| {
        let mut pads = part.pads.iter();
        pads.len() > 0 && pads.all(|pad| pad.layers.contains(LayerId(0)) && !pad.layers.contains(bottom))
    };
    let n = parts.iter().position(is_on_one_side).unwrap();
    Arc::make_mut(&mut parts[n]).place.at.x += 1000;
    assert_eq!(changed(before, &moved), [LayerId(0)]);
}
