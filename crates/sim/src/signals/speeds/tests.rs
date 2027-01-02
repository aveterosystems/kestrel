use std::sync::Arc;

use ecad_model::{LayerId, Net, NetClass, PadShape, Point};

use super::*;
use crate::small_boards::{F, add, board, part, smd};
use crate::{Protocol, Rise};

const NONE: NetId = NetId(0);

/// Nets by name and class. Those of class 1 are for PCI Express.
fn with_nets(nets: &[(&str, u32)]) -> Board {
    let mut b = board(2, 35.0, 1.0);
    let net = |&(name, class): &(&str, u32)| Net {
        name: name.into(),
        class,
    };
    b.nets = Arc::new(nets.iter().map(net).collect());
    let class = |name: &str| NetClass {
        name: name.into(),
        ..NetClass::default()
    };
    b.classes = Arc::new(vec![class("Default"), class("85R PCIe")]);
    b
}

fn pin(b: &mut Board, reference: &str, net: NetId, function: &str) {
    let mut pad = smd("1", Point::ZERO, PadShape::Rect, 1.0, 1.0, net, LayerId(F.0));
    pad.function = Some(function.into());
    add(b, part(reference, Point::ZERO, vec![pad]));
}

fn found(speeds: &Speeds, net: u32) -> (&'static str, Option<Told>) {
    let speed = speeds.of(Signal::of(speeds.board, NetId(net)), &Signals::default());
    let Kind::Link(link) = speed.kind else {
        return ("slow", speed.told);
    };
    (link.name, speed.told)
}

#[test]
fn the_first_that_says_anything_is_believed() {
    let mut b = with_nets(&[
        ("", 0),
        ("USB_D+", 1),
        ("USB_D-", 1),
        ("RX_P", 1),
        ("RX_N", 1),
        ("Net-(R1-Pad1)", 0),
        ("out3", 0),
        ("Net-(D3-A)", 0),
        ("x", 0),
        ("y", 0),
        ("z", 0),
    ]);
    pin(&mut b, "U1", NetId(1), "SCL");
    pin(&mut b, "U1", NetId(8), "GPIO3_SCL");
    pin(&mut b, "U2", NetId(8), "SDA");
    pin(&mut b, "U2", NONE, "SDA");
    let joined = [
        vec![NetId(5), NetId(1), NetId(9)],
        vec![NetId(6), NetId(7)],
        vec![NetId(7), NetId(9), NetId(10)],
    ];
    let speeds = Speeds::new(&b, &joined[..2]);
    assert_eq!(found(&speeds, 2), ("USB 2.0 High Speed", Some(Told::Name)));
    assert_eq!(found(&speeds, 3), ("PCI Express at 5 GT/s", Some(Told::Class(1))));
    assert_eq!(found(&speeds, 5), ("USB 2.0 High Speed", Some(Told::Joined(NetId(1)))));
    assert_eq!(found(&speeds, 6), ("slow", Some(Told::Joined(NetId(7)))));
    assert_eq!(found(&speeds, 8), ("slow", Some(Told::Pin(2, 0))));
    assert_eq!(found(&speeds, 10), ("Ordinary logic", None));
    // One light among several nets says nothing of the rest.
    assert_eq!(found(&Speeds::new(&b, &joined[2..]), 10).1, None);
}

#[test]
fn what_the_user_says_goes_before_all() {
    let b = with_nets(&[("", 0), ("LED", 0)]);
    let speeds = Speeds::new(&b, &[]);
    let signal = Signal::of(&b, NetId(1));
    assert_eq!(speeds.of(signal, &Signals::default()).edge(), None);
    let said = Signals {
        edges: vec![Rise {
            net: "LED".into(),
            seconds: 1e-10,
        }],
        ..Signals::default()
    };
    let speed = speeds.of(signal, &said);
    assert_eq!(
        (speed.kind, speed.edge()),
        (Kind::Slow, Some(Edge::from_10_to_90(1e-10)))
    );
}

#[test]
fn a_protocol_on_the_net_goes_before_one_on_its_class_and_both_before_a_guess() {
    // The third net is behind a capacitor on the first, and the class of the first two is 1.
    let b = with_nets(&[("", 0), ("USB_D+", 1), ("x", 1), ("Net-(C1-Pad2)", 0), ("y", 0)]);
    let speeds = Speeds::new(&b, &[vec![NetId(1), NetId(3)]]);
    let mut said = Signals {
        protocols: vec![Protocol {
            name: "Backplane".into(),
            seconds: 60e-12,
        }],
        ..Signals::default()
    };
    let of = |net: u32, said: &Signals| {
        let speed = speeds.of(Signal::of(&b, NetId(net)), said);
        (speed.kind.name(said).to_owned(), speed.told.clone(), speed.is_guess())
    };
    assert!(of(1, &said).2 && of(4, &said).2);
    said.carry(Carrier::Class("85R PCIe".into()), Some("USB 3".into()));
    for net in [1, 2, 3] {
        assert_eq!(
            of(net, &said),
            ("USB 3".into(), Some(Told::SetOnClass(1)), false),
            "{net}"
        );
    }
    assert!(of(4, &said).2);
    said.carry(Carrier::Net("USB_D+".into()), Some("Backplane".into()));
    for net in [1, 3] {
        assert_eq!(of(net, &said), ("Backplane".into(), Some(Told::Set(NetId(1))), false));
    }
    assert_eq!(of(2, &said).0, "USB 3");
    let edge = speeds.of(Signal::of(&b, NetId(3)), &said).edge();
    assert_eq!(edge, Some(Edge::from_10_to_90(60e-12)));
    said.carry(Carrier::Net("Net-(C1-Pad2)".into()), Some(Kind::SLOW.into()));
    assert_eq!(speeds.of(Signal::of(&b, NetId(3)), &said).edge(), None);
    said.carry(Carrier::Net("Net-(C1-Pad2)".into()), None);
    // One that is not there any more, as in a file changed by hand, sets nothing.
    said.protocols.clear();
    assert_eq!(of(1, &said).1, Some(Told::SetOnClass(1)));
}

#[test]
fn a_slow_net_behind_a_pull_up_does_not_slow_the_others() {
    let b = with_nets(&[("", 0), ("a", 0), ("b", 0), ("c", 0)]);
    let mut said = Signals::default();
    said.carry(Carrier::Net("a".into()), Some(Kind::SLOW.into()));
    let of = |joined: &[u32]| {
        let speeds = Speeds::new(&b, &[joined.iter().map(|n| NetId(*n)).collect()]);
        speeds.of(Signal::of(&b, NetId(2)), &said).edge()
    };
    assert_eq!((of(&[1, 2]), of(&[1, 2, 3]).is_some()), (None, true));
}

#[test]
fn a_pair_that_sends_or_receives_is_a_serial_link_where_nothing_says_which() {
    let mut b = with_nets(&[
        ("", 0),
        ("C1_TX1_P", 0),
        ("C1_TX1_N", 0),
        ("TX_P", 0),
        ("TX_N", 0),
        ("TX", 0),
    ]);
    pin(&mut b, "J1", NetId(1), "SSTX+");
    let speeds = Speeds::new(&b, &[]);
    assert_eq!(found(&speeds, 1), ("USB 3", Some(Told::Pin(0, 0))));
    assert_eq!(found(&speeds, 3), ("LVDS", Some(Told::Name)));
    assert_eq!(found(&speeds, 5), ("Ordinary logic", None));
}
