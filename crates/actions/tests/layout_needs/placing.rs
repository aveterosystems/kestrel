//! That placing goes by what was said, and that a move says what it did to it.

use super::*;

#[test]
fn placing_goes_by_what_was_said() {
    let gap = |draft: &mut Draft| {
        take(draft, "place_parts", json!({ "parts": ["*"] })).unwrap();
        let board = draft.board();
        let need = ask(board, Sort::Near, &["C1", "U2.2"], Some(mm(1.5))).unwrap();
        let need = Need {
            ask: need,
            ..needs(board)[0].clone()
        };
        ecad_needs::judge(board, &[need])[0].met.unwrap()
    };
    assert!(
        !gap(&mut draft()),
        "the capacitor of the first chip is found to belong there"
    );
    let mut told = draft();
    let mut need = from_the_sheet("near", &["C1", "U2.2"]);
    need["mm"] = 1.5.into();
    set(&mut told, json!([need])).unwrap();
    assert!(gap(&mut told));
}

fn area(of: &[&str], corners: Value) -> Value {
    json!({ "ask": "within", "of": of, "area": corners, "why": "The filter goes here", "source": "user" })
}

#[test]
fn placing_puts_a_circuit_in_its_area() {
    let mut draft = draft();
    let done = set(&mut draft, json!([area(&["R1", "C2"], json!([[7, -7], [-1, -2]]))])).unwrap();
    assert_eq!(done.said, "Added 1 layout need.");
    let judged = |draft: &Draft| {
        let mut needs = needs(draft.board());
        needs.retain(|need| matches!(need.ask, Ask::Within { .. }));
        let judged = ecad_needs::judge(draft.board(), &needs);
        (short(draft.board(), &needs[0], &judged[0]), judged[0].met.unwrap())
    };
    let before = "R1, C2 belong within 8 mm by 5 mm, from [-1, -7] to [7, -2]: 10.5 mm outside";
    assert_eq!(judged(&draft), (before.to_owned(), false));
    take(&mut draft, "place_parts", json!({ "parts": ["*"] })).unwrap();
    assert!(judged(&draft).1, "{}", judged(&draft).0);
}

#[test]
fn an_area_that_makes_no_sense_is_refused() {
    let one = |corners: Value| refused(area(&["R1", "C2"], corners));
    assert_eq!(
        one(json!([[0, 0], [2, 2]])),
        "The parts don't fit in 2 mm by 2 mm. Make the area larger."
    );
    assert_eq!(one(json!([[500, 0], [600, 90]])), "The area is off the board.");
    assert_eq!(
        one(json!([[0, 0], [0, 9]])),
        "within R1, C2: area has two corners on one line."
    );
    let corners = "within R1, C2: area takes two corners as [x, y] in mm, such as [[10, 10], [40, 25]].";
    assert_eq!(one(json!([[0, 0]])), corners);
    let missing = "within R1, C2: within needs area, two corners of it across from each other.";
    assert_eq!(one(Value::Null), missing);
    let mut near = from_the_sheet("near", &["C1", "U2.2"]);
    let mut both = draft();
    set(&mut both, json!([area(&["C2", "R1"], json!([[-1, -7], [7, -2]]))])).unwrap();
    // The same parts in another order are the same room.
    set(&mut both, json!([area(&["R1", "C2"], json!([[-1, -7], [7, -1]]))])).unwrap();
    assert_eq!(Corrections::on(both.board()).needs.len(), 1);
    assert_eq!(
        set(&mut both, json!([area(&["C1", "C2"], json!([[-8, -7], [-1, 2]]))])).unwrap_err(),
        "Some of these are in another room already: Room of C2, R1. Remove that one first."
    );
    near["firm"] = true.into();
    assert_eq!(refused(near), "near C1, U2.2: Only within takes area and firm.");
}

/// No source says how far in a connector may be, so its need can't be missed, and it used to pass without a word.
#[test]
fn a_part_that_finds_no_room_at_the_edge_is_named() {
    let placed = |board: Board| {
        let mut draft = Draft::new(of(board)).unwrap();
        set(&mut draft, json!([from_the_sheet("edge", &["C2"])])).unwrap();
        take(&mut draft, "place_parts", json!({ "parts": ["C2"] })).unwrap()
    };
    let is_named = |done: &ecad_actions::Done| {
        let says = |text: &String| text.contains("No room at the board edge for C2");
        says(&done.said) && done.left.iter().any(says)
    };
    // Nothing but the edge pulls at it.
    let mut free = board();
    let alone = part("C2", (0., 6.), &[(0, ""), (0, "")]);
    Arc::make_mut(&mut free.footprints)[4] = alone;
    let mut full = free.clone();
    assert!(!is_named(&placed(free)));
    // Old tracks of another net along every edge.
    let corners = [(-8., -8.), (8., -8.), (8., 8.), (-8., 8.), (-8., -8.)];
    let mut wall = |ends: &[sketch::At]| Track {
        width: 4 * MM,
        ..sketch::track(5, 0, ends[0], ends[1])
    };
    full.tracks = Arc::new(corners.windows(2).map(&mut wall).collect());
    assert!(is_named(&placed(full)));
}

/// Its courtyard keeps 2.5 mm in front of the antenna clear. That is at the edge when the antenna is not.
#[test]
fn placing_has_the_antenna_of_a_module_at_the_edge() {
    let mut board = board();
    let fab = board.layers.len() as u8;
    Arc::make_mut(&mut board.layers).push(Layer {
        name: "F.Fab".into(),
        title: None,
        kind: LayerKind::Fab,
        side: Side::Top,
    });
    let outline = |layer, (left, top): sketch::At, (right, bottom): sketch::At| {
        let corners = [(left, top), (right, top), (right, bottom), (left, bottom), (left, top)];
        let lines: Vec<Shape> = corners
            .windows(2)
            .map(|ends| sketch::line(layer, 0, ends[0], ends[1]))
            .collect();
        lines
    };
    let parts = Arc::make_mut(&mut board.footprints);
    let module = Arc::make_mut(&mut parts[0]);
    module.library = "RF_Module:ESP32-WROOM-32".into();
    module.shapes = outline(fab, (-3., -5.), (3., 5.));
    module.shapes.extend(outline(YARD, (-3.5, -7.5), (3.5, 5.5)));
    let mut draft = Draft::new(of(board)).unwrap();
    take(&mut draft, "place_parts", json!({ "parts": ["*"] })).unwrap();
    let needs = needs(draft.board());
    let judged = ecad_needs::judge(draft.board(), &needs);
    let at = needs
        .iter()
        .position(|need| need.kind == ecad_needs::Kind::Antenna)
        .unwrap();
    assert_eq!(judged[at].met, Some(true), "{:?}", judged[at]);
    // A track past its end, on the board or not, is in front of the antenna.
    let room = &needs[at + 1];
    assert_eq!(heading(draft.board(), room), "U1 antenna clear of copper");
    let mut crossed = draft.board().clone();
    let place = crossed.footprints[0].place;
    let far = |x: f64| {
        let at = place.apply(Point::mm(x, -9.0));
        (ecad_model::to_mm(at.x), ecad_model::to_mm(at.y))
    };
    crossed.tracks = Arc::new(vec![sketch::track(5, 0, far(-2.0), far(2.0))]);
    let judged = ecad_needs::judge(&crossed, std::slice::from_ref(room)).remove(0);
    assert_eq!(judged.met, Some(false));
    let said = ecad_actions::needs::short(&crossed, room, &judged);
    assert!(
        said.starts_with("The antenna of U1 has 3.") && said.ends_with("needs at least 15 mm"),
        "{said}"
    );
    // An area that comes too close says it, and one behind the pads doesn't.
    let done = take(&mut draft, "add_area", json!({ "net": "GND", "layers": "all" })).unwrap();
    let is_said = |done: &ecad_actions::Done| done.left.iter().any(|left| left.starts_with("The antenna of U1 has "));
    assert!(is_said(&done), "{:?}", done.left);
    draft.undo().unwrap();
    let behind = [(-3.0, 0.0), (3.0, 0.0), (3.0, 4.0), (-3.0, 4.0)].map(|(x, y)| {
        let at = place.apply(Point::mm(x, y));
        [ecad_model::to_mm(at.x), ecad_model::to_mm(at.y)]
    });
    let area = json!({ "net": "GND", "layers": "all", "corners_mm": behind });
    let done = take(&mut draft, "add_area", area).unwrap();
    assert!(!is_said(&done), "{:?}", done.left);
}

#[test]
fn a_part_that_no_source_gives_a_limit_for_is_said_with_how_far_off_it_is() {
    let board = board();
    let near = |of: [&str; 2], limit| Need {
        ask: ask(&board, Sort::Near, &of, limit).unwrap(),
        ..needs(&board)[0].clone()
    };
    let said = |needs: &[Need]| without_limit(&board, needs, &ecad_needs::judge(&board, needs));
    let (close, far) = (near(["C1", "U1.2"], None), near(["C2", "U1.2"], None));
    let judged = near(["C1", "U1.2"], Some(mm(1.0)));
    assert_eq!(said(std::slice::from_ref(&judged)), None);
    let all = said(&[judged, close, far]).unwrap();
    assert!(
        all.starts_with("Without a limit from a source: 2 parts. The furthest is C2, ")
            && all.ends_with(" mm from U1.2."),
        "{all}"
    );
}

#[test]
fn a_move_says_what_it_did_to_the_layout() {
    let mut draft = draft();
    let mut near = from_the_sheet("near", &["C1", "U1.1"]);
    near["mm"] = 3.into();
    set(&mut draft, json!([near])).unwrap();
    let mut to = |x: f64, y: f64| {
        let spot = json!({ "parts": [{ "part": "C1", "x_mm": x, "y_mm": y }] });
        take(&mut draft, "move_parts", spot).unwrap()
    };
    let far = to(6., -7.);
    assert!(
        far.left
            .iter()
            .any(|line| line.starts_with("C1 is ") && line.contains("U1.1")),
        "{far:?}"
    );
    let over = to(-6., 0.);
    assert!(over.left.contains(&"U1 overlaps C1".to_owned()), "{over:?}");
    let good = to(-3., 0.);
    assert!(!good.left.iter().any(|line| line.contains("C1")), "{good:?}");
    assert!(good.said.contains("Estimated tracks"), "{good:?}");
    let off = to(40., 0.);
    assert!(off.left[0].starts_with("C1 is off the board"), "{off:?}");
    assert!(
        off.said.ends_with("Still beside the board, and not counted: 1 part."),
        "{off:?}"
    );
}
