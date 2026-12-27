use std::sync::Arc;

use ecad_edit::Item;
use ecad_model::*;

use super::*;

fn line(net: u32, from: (f64, f64), to: (f64, f64)) -> Track {
    Track {
        shape: TrackShape::Line {
            start: Point::mm(from.0, from.1),
            end: Point::mm(to.0, to.1),
        },
        width: mm(0.2),
        layer: LayerId(0),
        net: NetId(net),
        locked: false,
        src: None,
    }
}

fn part(name: &str, at: (f64, f64), angle: f64) -> Arc<Footprint> {
    Arc::new(Footprint {
        uuid: name.into(),
        place: Placement {
            at: Point::mm(at.0, at.1),
            angle,
        },
        pads: vec![Pad::default()],
        ..Footprint::default()
    })
}

fn board(parts: Vec<Arc<Footprint>>, tracks: Vec<Track>) -> Board {
    let net = |name: &str| Net {
        name: name.into(),
        class: 0,
    };
    Board {
        nets: Arc::new(vec![net(""), net("A"), net("B")]),
        footprints: Arc::new(parts),
        tracks: Arc::new(tracks),
        ..Board::default()
    }
}

/// Two nets: one with a corner whose later piece is drawn towards it, and one with an arc.
fn routed() -> Vec<Track> {
    let mut arc = line(2, (0., 5.), (0., 0.));
    arc.shape = TrackShape::Arc(Arc3 {
        start: Point::mm(20., 0.),
        mid: Point::mm(20. + 50f64.sqrt(), 10. - 50f64.sqrt()),
        end: Point::mm(30., 10.),
    });
    vec![line(1, (0., 0.), (10., 0.)), line(1, (10., 8.), (10., 0.)), arc]
}

#[test]
fn a_part_glides_from_where_it_was_the_shorter_way_round() {
    let before = board(vec![part("U1", (0., 0.), 170.), part("R1", (5., 5.), 0.)], vec![]);
    let after = board(vec![part("U1", (10., 0.), -170.), part("R1", (5., 5.), 0.)], vec![]);
    let passage = BoardPassage::new(&before, &after).unwrap();
    assert_eq!(passage.changed(), [Item::Footprint(0)]);
    assert_eq!(passage.at(0.).0.footprints[0].place, before.footprints[0].place);
    let half = passage.at(passage.seconds() / 2.).0.footprints[0].place;
    assert!(half.at.x > mm(5.) && half.at.x < mm(10.), "it sets out fast: {half:?}");
    assert!(half.angle.abs() > 170., "{half:?}");
    let (end, there) = passage.at(passage.seconds());
    assert_eq!((&end.footprints, there.len()), (&after.footprints, 1));
}

#[test]
fn tracks_grow_on_from_each_other_until_they_are_there() {
    let (before, after) = (board(vec![], vec![]), board(vec![], routed()));
    let passage = BoardPassage::new(&before, &after).unwrap();
    assert!(passage.at(0.).1.is_empty(), "nothing is there at first");
    let steps = 50;
    let mut corner = false;
    for step in 1..steps {
        let (now, there) = passage.at(passage.seconds() * f64::from(step) / f64::from(steps));
        let ends = |n: usize| match now.tracks[n].shape {
            TrackShape::Line { start, end } => (start, end),
            TrackShape::Arc(arc) => (arc.start, arc.end),
        };
        // The second piece starts at the corner, though its track is drawn towards it.
        if there.contains(&Item::Track(1)) && now.tracks[1].shape != after.tracks[1].shape {
            corner = true;
            assert_eq!(ends(1).0, Point::mm(10., 0.));
            assert_eq!(ends(0).1, Point::mm(10., 0.));
        }
        if let TrackShape::Arc(arc) = now.tracks[2].shape {
            let far = arc.end.distance(Point::mm(20., 10.));
            assert!((far - mm(10.) as f64).abs() < 5., "off the arc by {far}");
        }
    }
    assert!(corner);
    let (end, there) = passage.at(passage.seconds());
    assert_eq!((&end.tracks, there.len()), (&after.tracks, 3));
    let laid = passage.laid(NetId(1)).unwrap();
    assert!(laid > 0. && laid <= passage.seconds() && passage.laid(NetId(0)).is_none());
}

#[test]
fn a_via_comes_when_its_track_gets_there() {
    let before = board(vec![], vec![]);
    let mut after = board(vec![], routed());
    after.vias = Arc::new(vec![Via {
        at: Point::mm(10., 0.),
        net: NetId(1),
        ..Via::default()
    }]);
    let passage = BoardPassage::new(&before, &after).unwrap();
    let mut step = 0.;
    while !passage.at(step).1.contains(&Item::Via(0)) {
        step += 0.01;
    }
    let now = passage.at(step).0;
    assert_eq!(now.tracks[0].shape, after.tracks[0].shape);
    assert_ne!(now.tracks[1].shape, after.tracks[1].shape);
}

#[test]
fn copper_that_only_has_other_numbers_stays_still() {
    let before = board(vec![], routed());
    let mut after = board(vec![], routed().into_iter().rev().collect());
    assert!(BoardPassage::new(&before, &after).is_none());
    // One more on top of another is new all the same.
    Arc::make_mut(&mut after.tracks).push(routed()[0]);
    let passage = BoardPassage::new(&before, &after).unwrap();
    assert_eq!(passage.changed(), [Item::Track(3)]);
}

#[test]
fn everything_is_there_within_seconds_however_much_it_is() {
    let parts = (0..500)
        .map(|n| part(&format!("R{n}"), (f64::from(n), 0.), 0.))
        .collect();
    let tracks: Vec<Track> = (0..3000)
        .map(|n| line(n + 1, (f64::from(n), 0.), (f64::from(n), 5.)))
        .collect();
    let passage = BoardPassage::new(&board(vec![], vec![]), &board(parts, tracks)).unwrap();
    assert!(passage.seconds() < 7., "{}", passage.seconds());
}

fn wire(from: (f64, f64), to: (f64, f64)) -> Wire {
    Wire {
        kind: WireKind::Wire,
        start: Point::mm(from.0, from.1),
        end: Point::mm(to.0, to.1),
        width: 0,
        style: LineStyle::default(),
        colour: None,
        src: None,
    }
}

#[test]
fn a_sheet_ends_as_it_is_and_a_junction_waits_for_its_wires() {
    let before = Sheet::default();
    let corner = Point::mm(10., 0.);
    let after = Arc::new(Sheet {
        wires: Arc::new(vec![
            wire((0., 0.), (10., 0.)),
            wire((10., 8.), (10., 0.)),
            wire((10., 0.), (20., 0.)),
        ]),
        junctions: Arc::new(vec![Junction {
            at: corner,
            diameter: 0,
            src: None,
        }]),
        no_connects: Arc::new(vec![Point::mm(20., 0.), Point::mm(50., 0.)]),
        no_connect_sources: Arc::new(vec![Some(1), Some(2)]),
        ..Sheet::default()
    });
    let passage = SheetPassage::new(&before, &after).unwrap();
    let first = passage.at(0.);
    assert_eq!((first.wires.len(), first.junctions.len()), (0, 0));
    assert_eq!(
        (&*first.no_connects, &*first.no_connect_sources),
        (&vec![Point::mm(50., 0.)], &vec![Some(2)])
    );
    let mut step = 0.;
    while passage.at(step).junctions.is_empty() {
        step += 0.01;
    }
    assert_eq!(passage.at(step).wires[0], after.wires[0]);
    let end = passage.at(passage.seconds());
    assert_eq!(
        (&end.wires, &end.junctions, &end.no_connects),
        (&after.wires, &after.junctions, &after.no_connects)
    );
    assert!(SheetPassage::new(&after, &after).is_none());
}
