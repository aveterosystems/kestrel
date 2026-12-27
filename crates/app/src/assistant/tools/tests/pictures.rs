//! The picture that the agent looks at, held against where things are on the board.

use ecad_assist::Tools;
use ecad_model::{LayerKind, Point, Rect, Shape, Side, to_mm};
use gpui::TestAppContext;
use serde_json::json;

use super::{figure_before, tools};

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
