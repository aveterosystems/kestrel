use std::sync::Arc;

use ecad_model::{Board, LayerId, NetId, Schematic, mm};

use crate::design::{
    Design,
    electrical::{ampacity, microstrip, ohms},
    names::{by_name, length, net_short},
};

#[test]
fn current_matches_the_ipc_2221_chart() {
    // 10 mil of 35 µm copper on an outer layer carries 0.885 A for a 10 °C rise.
    assert!((ampacity(254_000, 35_000, true) - 0.885).abs() < 0.01);
    assert!((ampacity(254_000, 35_000, false) - 0.4425).abs() < 0.005);
    // A square of one ounce copper is about half a milliohm.
    assert!((ohms(1e6, 1_000_000, 35_000) - 0.000491).abs() < 1e-5);
}

#[test]
fn widths_for_an_impedance_solve_the_formula() {
    let d = crate::example::design();
    let top = d.facts.copper[0];
    let w = d.width_for(50., top).expect("the top layer has a plane under it");
    assert!((microstrip(w as f64, 100_000., d.foil(top) as f64, 4.5) - 50.).abs() < 0.01);
    assert_eq!(d.width_for(50., d.facts.copper[1]), None);
    assert_eq!(d.width_for(5000., top), None);
}

#[test]
fn names_sort_and_read_the_way_people_write_them() {
    let mut v = vec!["C10", "c2", "C1", "C02", "R1", "+3V3", "C", ""];
    v.sort_by(|a, b| by_name(a, b));
    assert_eq!(v, ["", "+3V3", "C", "C1", "C02", "c2", "C10", "R1"]);
    assert_eq!(net_short("/Debugger/~{RESET}{slash}EN"), "RESET/EN");
    assert_eq!(net_short("/VBUS"), "VBUS");
    assert_eq!(net_short("~{OPEN"), "OPEN");
    assert_eq!(net_short("unconnected-(U5-P3-Pad15)"), "Not connected");
}

#[test]
fn figures_add_up() {
    let d = crate::example::design();
    let all: f64 = d.facts.nets.iter().map(|n| n.length).sum();
    let direct: f64 = d.board.tracks.iter().map(length).sum();
    assert!((all - direct).abs() < 1.);
    assert_eq!(d.facts.nets.iter().map(|n| n.vias).sum::<usize>(), d.board.vias.len());
    assert_eq!(
        d.facts.bom.iter().map(|g| g.parts.len()).sum::<usize>(),
        d.facts.part_list.len()
    );
    assert_eq!(d.facts.size, Some((mm(58.4), mm(22.9))));
    assert_eq!(d.facts.role[..3], ["Top", "Ground", "Power"]);
}

#[test]
fn sheets_are_listed_under_their_parents_in_page_order() {
    let place = |parent, page: &str| ecad_model::SheetInstance {
        sheet: 0,
        parent,
        name: page.into(),
        path: page.into(),
        page: page.into(),
    };
    let s = Schematic {
        sheets: Arc::new(vec![Arc::default()]),
        // In the order files are read: everything on one level before the next.
        instances: Arc::new(vec![
            place(None, "1"),
            place(Some(0), "10"),
            place(Some(0), "2"),
            place(Some(2), "4"),
            place(Some(1), "11"),
            place(Some(2), "3"),
        ]),
    };
    let list = Design::new(Board::default(), s).facts.sheet_list;
    let list: Vec<_> = list.iter().map(|l| (l.at, l.deep)).collect();
    assert_eq!(list, [(0, 0), (2, 1), (5, 2), (3, 2), (1, 1), (4, 2)]);
}

#[test]
fn an_empty_or_odd_board_is_no_trouble() {
    let d = Design::new(Board::default(), Schematic::default());
    assert_eq!((d.facts.copper.len(), d.net_name(NetId(9)).as_str()), (0, "No net"));
    // A track on a net and a layer that do not exist.
    let mut board = crate::example::design().board;
    let tracks = Arc::make_mut(&mut board.tracks);
    tracks[0].net = NetId(9999);
    tracks[1].layer = LayerId(120);
    assert_eq!(Design::new(board, Schematic::default()).facts.role.len(), 8);
}
