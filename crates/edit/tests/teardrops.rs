//! Teardrops set on pads and vias, and their areas, and how areas join pads, as far as the saved file.

mod common;

use std::sync::Arc;

use common::*;
use ecad_edit::*;
use ecad_kicad::write_board;
use ecad_model::*;

fn saved(loaded: &ecad_kicad::LoadedBoard, board: &Board) -> (String, Board) {
    let text = String::from_utf8_lossy(&write_board(loaded, board).unwrap().to_bytes()).into_owned();
    let folder = Folder::new("teardrops");
    let path = folder.0.join("saved.kicad_pcb");
    std::fs::write(&path, &text).unwrap();
    (text, load(&path).board)
}

fn area(net: NetId, layer: LayerId) -> New {
    let ring = vec![Point::mm(100., 100.), Point::mm(101., 100.), Point::mm(100.5, 101.)];
    let mut zone = Zone {
        teardrop: true,
        priority: 30000,
        clearance: 0,
        join: PadJoin::Solid,
        fills: vec![ZoneFill {
            layer,
            outline: ring.clone(),
            island: false,
        }],
        ..(*match New::area([layer].into_iter().collect(), net, ring.clone(), None) {
            New::Zone(z) => z,
            _ => unreachable!(),
        })
        .clone()
    };
    zone.pour.islands = Islands::Keep;
    New::Zone(Arc::new(zone))
}

#[test]
fn settings_and_areas_come_and_go_in_one_step_and_are_saved() {
    let loaded = load(&small());
    let mut history = History::new(loaded.board.clone());
    let on = Teardrop {
        enabled: true,
        length_ratio: 0.6,
        ..Teardrop::default()
    };
    let pad = (0..loaded.board.footprints.len() as u32)
        .find(|&f| !loaded.board.footprints[f as usize].pads.is_empty())
        .unwrap();
    let net = loaded.board.vias[0].net;
    let zones = loaded.board.zones.len();
    let command = Command::Teardrops {
        set: vec![(Anchor::Via(0), on), (Anchor::Pad(pad, 0), on)],
        remove: vec![],
        add: vec![area(net, LayerId(0))],
        adding: true,
    };
    history.apply(&command).unwrap();
    let board = history.board().clone();
    let (text, again) = saved(&loaded, &board);
    assert!(text.contains("(enabled yes)") && text.contains("(type padvia)"));
    assert_eq!(again.vias[0].teardrop, on);
    assert_eq!(again.footprints[pad as usize].pads[0].teardrop, on);
    assert_eq!(again.zones.len(), zones + 1);
    let drop = again.zones.iter().find(|z| z.teardrop).unwrap();
    assert_eq!((drop.priority, drop.fills.len(), drop.net), (30000, 1, net));
    // Taking them away again leaves the file as it was.
    let undo = Command::Teardrops {
        set: vec![
            (Anchor::Via(0), Teardrop::default()),
            (Anchor::Pad(pad, 0), Teardrop::default()),
        ],
        remove: vec![Item::Zone(zones as u32)],
        add: vec![],
        adding: false,
    };
    history.apply(&undo).unwrap();
    let (text, _) = saved(&loaded, history.board());
    assert_eq!(text, std::fs::read_to_string(small()).unwrap());
    assert_eq!(history.labels().last(), Some("Remove teardrops"));
}

#[test]
fn only_teardrops_can_be_removed_this_way() {
    let loaded = load(&small());
    let plain = loaded.board.zones.iter().position(|z| !z.teardrop).unwrap() as u32;
    let command = Command::Teardrops {
        set: vec![],
        remove: vec![Item::Zone(plain)],
        add: vec![],
        adding: false,
    };
    assert_eq!(command.on(&loaded.board).err(), Some(Error::NoItem(Item::Zone(plain))));
}

#[test]
fn how_areas_join_a_pad_is_saved_and_goes_back() {
    let loaded = load(&small());
    let mut history = History::new(loaded.board.clone());
    let is_free = |part: &Arc<Footprint>| part.pads.first().is_some_and(|pad| pad.joining.join.is_none());
    let part = loaded.board.footprints.iter().position(is_free).unwrap() as u32;
    for to in [PadJoin::Solid, PadJoin::Spokes, PadJoin::None] {
        history.apply(&Command::JoinPads(vec![(part, 0)], Some(to))).unwrap();
        let (_, again) = saved(&loaded, history.board());
        assert_eq!(again.footprints[part as usize].pads[0].joining.join, Some(to));
    }
    let width = |to| Command::PadSpokes(vec![(part, 0)], to);
    history.apply(&width(Some(mm(0.25)))).unwrap();
    let (text, again) = saved(&loaded, history.board());
    assert_eq!(
        again.footprints[part as usize].pads[0].joining.spoke_width,
        Some(mm(0.25))
    );
    assert!(text.contains("(thermal_bridge_width 0.25)"));
    history.apply(&width(None)).unwrap();
    history.apply(&Command::JoinPads(vec![(part, 0)], None)).unwrap();
    let (text, _) = saved(&loaded, history.board());
    assert_eq!(text, std::fs::read_to_string(small()).unwrap());
    let none = Command::JoinPads(vec![(part, 9999)], None);
    assert_eq!(history.apply(&none).unwrap_err(), Error::NoItem(Item::Footprint(part)));
}
