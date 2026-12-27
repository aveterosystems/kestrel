//! Connectors: their contacts land on the pads, they stay inside the courtyard, and they open the way KiCad's own
//! models of their relatives do.

use ecad_model::to_mm;

use super::{
    tests::layers,
    tests_outlined::{drawn, rectangle},
    *,
};

/// Where a connector takes its mate, as the footprint is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Opens {
    Up,
    Below,
    Right,
}

/// How much of the box around the model is covered on the side it opens to, and on the side across from that, from 0
/// to 1. Parts may stand back from their side by `depth`.
fn cover(generic: &Generic, opens: Opens, depth: f64) -> [f64; 2] {
    let mesh = generic.mesh();
    let points = || {
        let pieces = mesh.pieces.iter().filter(|p| p.colour == generic.housing);
        pieces.flat_map(|p| {
            p.indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| t.map(|i| p.vertices[i as usize].at))
        })
    };
    let edge = |axis: usize, far: fn(f32, f32) -> f32, from: f32| points().flatten().map(|p| p[axis]).fold(from, far);
    let min = [0, 1, 2].map(|i| edge(i, f32::min, f32::MAX));
    let max = [0, 1, 2].map(|i| edge(i, f32::max, f32::MIN));
    // A model's y points up, so what is below on the footprint is its lowest y.
    let (axis, open) = match opens {
        Opens::Up => (2, max[2]),
        Opens::Below => (1, min[1]),
        Opens::Right => (0, max[0]),
    };
    let [a, b] = [(axis + 1) % 3, (axis + 2) % 3];
    let whole = (max[a] - min[a]) * (max[b] - min[b]);
    let across = min[axis] + max[axis] - open;
    [open, across].map(|at| {
        let flat = points().filter(|t| t.iter().all(|p| (p[axis] - at).abs() < depth as f32));
        let area = |t: [[f32; 3]; 3]| {
            let side = |i: usize| [t[i][a] - t[0][a], t[i][b] - t[0][b]];
            let ([ax, ay], [bx, by]) = (side(1), side(2));
            (ax * by - ay * bx).abs() / 2.0
        };
        // A plate has a face on both of its sides.
        f64::from(flat.map(area).sum::<f32>() / whole)
    })
}

struct Case {
    name: &'static str,
    /// The body as drawn: left, top, right, bottom.
    body: [f64; 4],
    pads: Vec<(&'static str, [f64; 2])>,
    family: Family,
    height: f64,
    opens: Opens,
}

#[test]
fn headers_for_wires_open_as_kicads_own_models_do() {
    let row = |pitch: f64| vec![("1", [0.0, 0.0]), ("2", [pitch, 0.0]), ("3", [2.0 * pitch, 0.0])];
    let two = |a: f64, b: f64| vec![("1", [0.0, 0.0]), ("2", [a, 0.0]), ("3", [0.0, b]), ("4", [a, b])];
    let cases = [
        Case {
            name: "Connector_JST:JST_XH_B3B-XH-AM_1x03_P2.50mm_Vertical",
            body: [-2.45, -2.35, 7.45, 3.4],
            pads: row(2.5),
            family: Family::WireHeader,
            height: 7.0,
            opens: Opens::Up,
        },
        Case {
            name: "Connector_JST:JST_XH_S3B-XH-A-1_1x03_P2.50mm_Horizontal",
            body: [-2.45, -2.3, 7.45, 9.2],
            pads: row(2.5),
            family: Family::WireHeader,
            height: 6.1,
            opens: Opens::Below,
        },
        Case {
            name: "Connector_Molex:Molex_Mini-Fit_Jr_5566-04A_2x02_P4.20mm_Vertical",
            body: [-2.7, -2.05, 6.9, 7.55],
            pads: two(4.2, 5.5),
            family: Family::CellHeader,
            height: 12.8,
            opens: Opens::Up,
        },
        Case {
            name: "Connector_IDC:IDC-Header_2x02_P2.54mm_Latch_Vertical",
            body: [-3.13, -10.97, 5.67, 13.51],
            pads: two(2.54, 2.54),
            family: Family::BoxHeader,
            height: 9.0,
            opens: Opens::Up,
        },
        Case {
            name: "Connector_IDC:IDC-Header_2x02_P2.54mm_Latch_Horizontal",
            body: [4.38, -10.97, 15.53, 13.51],
            pads: two(2.54, 2.54),
            family: Family::BoxHeader,
            height: 9.0,
            opens: Opens::Right,
        },
    ];
    for case in cases {
        check(case);
    }
}

#[test]
fn sockets_for_boards_cards_and_flat_cables_open_to_their_mates() {
    let rows = |pitch: f64, by: f64| {
        let at = |i: usize| [(i / 2) as f64 * pitch, (i % 2) as f64 * by];
        let numbers = ["1", "2", "3", "4", "5", "6", "7", "8"];
        numbers.iter().enumerate().map(|(i, n)| (*n, at(i))).collect::<Vec<_>>()
    };
    let cases = [
        Case {
            name: "Connector_Samtec_HLE_THT:Samtec_HLE-104-02-xx-DV-PE_2x04_P2.54mm_Horizontal",
            body: [-1.27, -1.27, 8.89, 3.81],
            pads: rows(2.54, 2.54),
            family: Family::SocketStrip,
            height: 3.51,
            opens: Opens::Up,
        },
        Case {
            name: "Connector_Samtec_HSEC8:Samtec_HSEC8-104-X-X-DV_2x04_P0.8mm_Pol4_Socket",
            body: [-3.0, -0.5, 5.4, 5.1],
            pads: rows(0.8, 4.6),
            family: Family::EdgeSocket,
            height: 7.98,
            opens: Opens::Up,
        },
        Case {
            name: "Connector_PCBEdge:4UCON_10156_2x04_P1.27mm_Socket_Horizontal",
            body: [-3.68, -1.17, 7.5, 20.2],
            pads: rows(1.27, 3.8),
            family: Family::EdgeSocket,
            height: 8.3,
            opens: Opens::Below,
        },
        Case {
            name: "Connector_Hirose_DF40:Hirose_DF40C-08DS-0.4V_2x04_P0.4mm",
            body: [-1.2, -0.2, 2.4, 3.2],
            pads: rows(0.4, 3.0),
            family: Family::BoardToBoard,
            height: 1.0,
            opens: Opens::Up,
        },
        Case {
            name: "Connector_FFC-FPC:Hirose_FH12-4S-1SH_1x04-1MP_P1.0mm_Horizontal",
            body: [-2.5, 0.6, 5.5, 6.0],
            pads: vec![
                ("1", [0.0, 0.0]),
                ("2", [1.0, 0.0]),
                ("3", [2.0, 0.0]),
                ("4", [3.0, 0.0]),
            ],
            family: Family::FlexConnector,
            height: 2.5,
            opens: Opens::Below,
        },
    ];
    for case in cases {
        check(case);
    }
}

#[test]
fn a_wire_with_strain_relief_goes_through_its_second_hole() {
    let name = "Connector_Wire:SolderWire-0.5sqmm_1x01_D0.9mm_OD2.1mm_Relief";
    let mut part = drawn(
        name,
        "",
        &rectangle([-1.05, 0.0, 1.05, 12.0]),
        [-2.0, -2.0, 2.0, 14.0],
        &[("1", [0.0, 0.0]), ("", [0.0, 12.0])],
    );
    part.pads[1].kind = ecad_model::PadKind::Unplated;
    let mesh = generic(&part, &layers()).unwrap().mesh();
    let through = |y: f32| {
        let corners = mesh.pieces.iter().flat_map(|p| &p.vertices);
        corners
            .filter(|v| (v.at[1] + y).abs() < 1.1)
            .map(|v| v.at[2])
            .fold(f32::MAX, f32::min)
    };
    assert!(
        through(0.0) < -1.0 && through(12.0) < -1.0,
        "{} {}",
        through(0.0),
        through(12.0)
    );
}

fn check(case: Case) {
    let Case { name, body, .. } = case;
    // The courtyard goes around the pads too.
    let around = case.pads.iter().fold(body, |[l, t, r, b], (_, [x, y])| {
        [l.min(x - 1.0), t.min(y - 1.0), r.max(x + 1.0), b.max(y + 1.0)]
    });
    let part = drawn(name, "", &rectangle(body), around, &case.pads);
    let generic = generic(&part, &layers()).unwrap_or_else(|| panic!("{name} is a block"));
    assert_eq!(generic.family, case.family, "{name}");
    assert_eq!(to_mm(generic.sizes.height), case.height, "{name}");
    let fit = generic.fit;
    assert_eq!(
        (fit.on_pads, fit.inside_courtyard),
        (case.pads.len(), Some(true)),
        "{name}"
    );
    let [open, across] = cover(&generic, case.opens, 0.02);
    assert!(open < across * 0.9, "{name}: {open} open, {across} across from that");
}

#[test]
fn a_box_header_has_its_notch_on_the_side_of_contact_1() {
    let body = [-3.13, -5.1, 5.67, 7.64];
    let pads = [
        ("1", [0.0, 0.0]),
        ("2", [2.54, 0.0]),
        ("3", [0.0, 2.54]),
        ("4", [2.54, 2.54]),
    ];
    let name = "Connector_IDC:IDC-Header_2x02_P2.54mm_Vertical";
    let mesh = generic(&drawn(name, "", &rectangle(body), body, &pads), &layers())
        .unwrap()
        .mesh();
    let housing = mesh.pieces.iter().find(|p| p.colour == solid::colour::BODY).unwrap();
    // Near the middle of a wall only its floor has corners where the notch is, and none where the wall runs on.
    let top = |left: bool| {
        let near = |v: &&ecad_step::Vertex| (v.at[0] < 0.0) == left && (v.at[1] + 1.27).abs() < 2.4 && v.at[2] > 8.0;
        housing.vertices.iter().filter(near).count()
    };
    assert!(
        top(true) > 0 && top(false) == 0,
        "{} left, {} right",
        top(true),
        top(false)
    );
}
