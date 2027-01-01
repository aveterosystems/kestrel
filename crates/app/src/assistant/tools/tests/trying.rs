//! Ways to place parts that are looked at and not kept.

use super::*;

#[gpui::test]
fn ways_to_place_parts_are_compared_and_none_is_kept(cx: &mut TestAppContext) {
    let (reader, known, _) = tools(cx);
    let board = &known.design.board;
    let chip = &board.footprints[known.design.facts.part_of["U1"]];
    let (x, y) = (to_mm(chip.place.at.x), to_mm(chip.place.at.y));
    let way = |angle: f64| json!([{ "part": "U1", "x_mm": x, "y_mm": y, "angle": angle }]);
    let before = reader.call("read_copper", &json!({})).unwrap();
    let answer = reader
        .answer(
            "try_places",
            &json!({ "ways": [way(chip.place.angle + 90.), way(chip.place.angle + 180.)] }),
        )
        .unwrap();
    assert_eq!(answer.pictures.len(), 2, "{}", answer.text);
    let ways: Vec<&str> = answer.text.split("Way ").skip(1).collect();
    assert_eq!(ways.len(), 2);

    // The pins said to be on the left are there once it is moved.
    let first = ways[0].split("left, top to bottom: ").nth(1).unwrap();
    let pin = first.split(' ').next().unwrap();
    assert_eq!(reader.call("read_copper", &json!({})).unwrap(), before);
    assert!(reader.call("undo_action", &json!({})).unwrap_err().contains("no draft"));
    reader
        .call("move_parts", &json!({ "parts": way(chip.place.angle + 90.) }))
        .unwrap();
    let after = reader.call("read_copper", &json!({})).unwrap();
    let across = |number: &str| {
        let line = after
            .lines()
            .find(|line| line.starts_with(&format!("- U1.{number} ")))
            .unwrap();
        figure_before(line.split(" at ").nth(1).unwrap(), ", ")
    };
    let all = known.design.board.footprints[known.design.facts.part_of["U1"]]
        .pads
        .iter();
    let named = all.filter(|pad| after.contains(&format!("- U1.{} ", pad.number)));
    let least = named.map(|pad| across(&pad.number)).fold(f64::MAX, f64::min);
    assert!(
        (across(pin) - least).abs() < 0.11,
        "{pin} at {} and {least}",
        across(pin)
    );

    let refused = reader.call("try_places", &json!({ "ways": [] })).unwrap_err();
    assert!(refused.starts_with("ways has to be"), "{refused}");
}
