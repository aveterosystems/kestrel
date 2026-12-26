use std::sync::Arc;

use ecad_model::*;

use super::*;
use crate::sample::*;

fn facts(change: impl FnOnce(&mut Board)) -> Facts {
    let mut board = board();
    change(&mut board);
    Facts::new(&board, Arc::default(), no_text, None)
}

fn check(facts: &Facts, a: Item, b: Option<Item>, cases: &[(&str, bool)]) {
    for (source, wanted) in cases {
        let expression = Expression::parse(source).unwrap_or_else(|e| panic!("{source}: {e}"));
        let question = Question {
            facts,
            constraint: Constraint::Clearance,
            a,
            b,
            layer: Some(TOP),
            any_way: false,
        };
        assert_eq!(expression.holds(&question), *wanted, "{source}");
    }
}

#[test]
fn numbers_have_units_and_can_be_worked_out() {
    for (source, wanted) in [
        ("0.2mm", 200_000.0),
        ("10 mil", 254_000.0),
        ("1mm + 2 * 0.5mm", 2_000_000.0),
        ("(1mm - 0.5mm) / 2", 250_000.0),
        ("-1in", -25_400_000.0),
        ("3", 3.0),
    ] {
        assert_eq!(number(source), Ok(wanted), "{source}");
    }
    for source in ["", "1 parsec", "1mm +", "A.Width", "(1mm", "1/0"] {
        assert!(number(source).is_err(), "{source}");
    }
}

#[test]
fn mistakes_are_explained() {
    for (source, about) in [
        ("A.Wdith == 1mm", "Wdith"),
        ("A.isPlated('x')", "takes 0"),
        ("C.Width", "\"C\""),
        ("A.Width ==", "too early"),
        ("A.isRound()", "isRound"),
        ("A.Width # 1", "#"),
    ] {
        let error = Expression::parse(source).unwrap_err();
        assert!(error.contains(about), "{source}: {error}");
    }
    assert!(Expression::parse(&"(".repeat(10_000)).is_err());
}

#[test]
fn properties_of_tracks_and_vias() {
    let facts = facts(|_| {});
    let (a, b) = (
        track(HV, TOP, (0.0, 0.0), (10.0, 0.0)),
        via(GND, ViaKind::Micro, (5.0, 0.0)),
    );
    check(
        &facts,
        Item::Track(&a),
        Some(Item::Via(&b)),
        &[
            ("A.Type == 'Track' && B.Type == 'Via'", true),
            ("A.Type == 'track'", true),
            ("A.Type == 'Pad'", false),
            ("A.NetClass == 'HV'", true),
            ("A.NetClass == 'H?' && B.NetClass == 'Default'", true),
            // The class has no track width, so the default class is a part of it too.
            ("A.NetClass == 'Default' && A.NetName == 'HV'", true),
            ("A.hasExactNetclass('HV')", false),
            ("A.hasNetclass('HV')", true),
            ("A.NetName != 'GND' && A.NetName != 'HV'", false),
            ("A.Width == 0.2mm", true),
            ("A.Width > 0.1mm && A.Width < 8mil", true),
            ("A.Layer == '*.Cu' && L == 'F.Cu'", true),
            ("A.Layer == 'B.Cu'", false),
            ("B.isMicroVia() && !A.isMicroVia()", true),
            ("A.Via_Type == 'Micro'", true),
            // What a track does not have is neither equal nor unequal, and the via is a microvia.
            ("A.Via_Type != 'Micro'", false),
            ("A.existsOnLayer('In1.Cu')", true),
            ("A.existsOnLayer('B.Cu')", false),
            // `||` binds closer than `&&`.
            ("A.Type == 'Track' || A.Type == 'Via' && A.Type == 'Pad'", false),
        ],
    );
}

#[test]
fn how_a_via_closes_its_hole_is_in_kicads_words() {
    let facts = facts(|_| {});
    let mut via = via(GND, ViaKind::Micro, (5.0, 0.0));
    via.cover.filled = Some(true);
    via.cover.capped = Some(false);
    via.cover.tented[0] = Some(true);
    check(
        &facts,
        Item::Via(&via),
        None,
        &[
            ("A.Filling == 'Filled'", true),
            ("A.Capping == 'Not capped'", true),
            ("A.Front_Tenting == 'Tented'", true),
            ("A.Back_Tenting == 'From board stackup'", true),
            ("A.Front_Plugging == 'Plugged'", false),
            ("A.Back_Covering == 'From board stackup'", true),
        ],
    );
}

#[test]
fn pairs_are_known_by_their_names() {
    let facts = facts(|_| {});
    let (p, n) = (
        track(USB_P, TOP, (0.0, 0.0), (1.0, 0.0)),
        track(USB_N, TOP, (0.0, 1.0), (1.0, 1.0)),
    );
    let ground = track(GND, TOP, (0.0, 2.0), (1.0, 2.0));
    let cases = |coupled| {
        [
            ("A.inDiffPair('*')", true),
            ("A.inDiffPair('USB')", true),
            ("A.inDiffPair('USB_')", true),
            ("A.inDiffPair('PCI')", false),
            ("AB.isCoupledDiffPair()", coupled),
        ]
    };
    check(&facts, Item::Track(&p), Some(Item::Track(&n)), &cases(true));
    check(&facts, Item::Track(&p), Some(Item::Track(&ground)), &cases(false));
    check(&facts, Item::Track(&ground), None, &[("A.inDiffPair('*')", false)]);
}

#[test]
fn areas_and_courtyards_are_told_by_exact_shapes() {
    let facts = facts(|board| {
        board.zones = Arc::new(vec![Arc::new(zone("quiet", NetId::NONE, (0.0, 0.0), 10.0))]);
        board.footprints = Arc::new(vec![Arc::new(footprint(
            "U1",
            (20.0, 0.0),
            vec![pad("1", GND, (0.0, 0.0))],
        ))]);
    });
    let holds = |track: &Track, cases: &[(&str, bool)]| check(&facts, Item::Track(track), None, cases);
    holds(
        &track(GND, TOP, (1.0, 1.0), (9.0, 9.0)),
        &[
            ("A.intersectsArea('quiet')", true),
            ("A.enclosedByArea('q*')", true),
            ("A.insideCourtyard('U1')", false),
        ],
    );
    // The track is 0.2 mm wide, so this one just touches the side from outside.
    holds(
        &track(GND, TOP, (10.1, 1.0), (10.1, 9.0)),
        &[
            ("A.intersectsArea('quiet')", false),
            ("A.enclosedByArea('quiet')", false),
        ],
    );
    holds(
        &track(GND, TOP, (9.95, 1.0), (16.0, 1.0)),
        &[
            ("A.intersectsArea('quiet')", true),
            ("A.enclosedByArea('quiet')", false),
            ("A.intersectsCourtyard('U*')", false),
        ],
    );
    holds(
        &track(GND, TOP, (12.0, 1.0), (18.0, 1.0)),
        &[
            ("A.intersectsCourtyard('U*')", true),
            ("A.intersectsFrontCourtyard('Package:*')", true),
            ("A.intersectsBackCourtyard('U1')", false),
        ],
    );
    let on_bottom = track(GND, BOTTOM, (1.0, 1.0), (9.0, 9.0));
    check(
        &facts,
        Item::Track(&on_bottom),
        None,
        &[("A.intersectsArea('quiet')", false)],
    );
    // An area counts with its copper and not with its outline.
    let mut poured = zone("", GND, (1.0, 1.0), 20.0);
    for (corner, reaches) in [(None, false), (Some((12.0, 12.0)), false), (Some((9.0, 9.0)), true)] {
        poured.fills = corner
            .map(|at| ZoneFill {
                layer: TOP,
                outline: zone("", GND, at, 3.0).outline.concat(),
                island: false,
            })
            .into_iter()
            .collect();
        let cases = [("A.intersectsArea('quiet')", reaches)];
        check(&facts, Item::Zone(&poured, None), None, &cases);
    }
}

#[test]
fn footprints_have_places_in_sheets() {
    let facts = facts(|_| {});
    let f = footprint("U1", (0.0, 0.0), vec![pad("1", GND, (0.0, 0.0))]);
    check(
        &facts,
        Item::Pad(&f, &f.pads[0]),
        None,
        &[
            ("A.memberOfFootprint('U?')", true),
            ("A.memberOfFootprint('R*')", false),
            ("A.memberOfSheet('/Power/Input')", true),
            ("A.memberOfSheet('/Power')", false),
            ("A.memberOfSheetOrChildren('/Power')", true),
            ("A.memberOfSheetOrChildren('/Pow')", false),
            // What a pad does not have itself is that of its footprint.
            ("A.Reference == 'U1' && A.Pad_Number == 1", true),
            // KiCad reads text that is a number as one, and then no text is equal to it.
            ("A.Pad_Number == '1'", false),
        ],
    );
    check(
        &facts,
        Item::Footprint(&f),
        None,
        &[("A.getField('Reference') == 'U1'", true)],
    );
}

#[test]
fn only_what_is_between_two_pads_is_on_their_way() {
    let facts = facts(|board| {
        let ends = [("U1", (0.0, 0.0)), ("U2", (10.0, 0.0)), ("R1", (5.0, 5.0))];
        let part = |(name, at)| Arc::new(footprint(name, at, vec![pad("1", GND, (0.0, 0.0))]));
        board.footprints = Arc::new(ends.map(part).to_vec());
        board.tracks = Arc::new(vec![
            track(GND, TOP, (0.0, 0.0), (5.0, 0.0)),
            track(GND, TOP, (5.0, 0.0), (10.0, 0.0)),
            track(GND, TOP, (5.0, 0.0), (5.0, 5.0)),
        ]);
    });
    let tracks = facts.board.tracks.clone();
    let on = |n: usize| [("A.fromTo('U1-*', 'U2-1')", n < 2), ("A.fromTo('U1-1', 'X*')", false)];
    (0..3).for_each(|n| check(&facts, Item::Track(&tracks[n]), None, &on(n)));
}

#[test]
fn wildcards() {
    for (pattern, text, wanted) in [
        ("*", "", true),
        ("a*c", "abcbc", true),
        ("a?c", "ac", false),
        ("*_P", "USB_P", true),
        ("abc", "abcd", false),
        ("a*b*c", "axxbyy", false),
    ] {
        assert_eq!(matches_wildcard(pattern, text), wanted, "{pattern} on {text}");
    }
}
