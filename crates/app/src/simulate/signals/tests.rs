use std::{
    collections::HashSet,
    fs,
    sync::Arc,
    time::{Duration, Instant},
};

use ecad_model::NetId;
use ecad_sim::{
    Control, Setup, Target,
    impedance::{AlongNet, Piece, Return},
};
use gpui::{Entity, TestAppContext, VisualTestContext};

use super::{
    follow::{Bench, Travel, follow},
    judge::{Fault, judge, length},
};
use crate::{
    drawings::shows::OtherLayers,
    example,
    simulate::{
        Figure, ResultKind,
        signals::{Signal, signal_name, signals, squares},
        tests::{copy_of, painted},
    },
    workspace::{Selection, Workspace, tests::open},
};

const NET: NetId = NetId(1);
const PARTNER: NetId = NetId(2);

/// A millimetre of track for every figure, one after the other. `None` has no way back.
fn line(net: NetId, ohms: &[Option<f64>], y: i64) -> (NetId, AlongNet) {
    let at = |x: usize| ecad_model::Point::new(x as i64 * 1_000_000, y);
    let piece = |(i, z): (usize, &Option<f64>)| Piece {
        resistance: None,
        track: i,
        layer: ecad_model::LayerId(0),
        from: at(i),
        to: at(i + 1),
        width: 200_000,
        impedance: *z,
        differential: z.map(|z| z * 2.),
        delay: z.map(|_| 6e-9),
        apart: false,
        path: if z.is_some() { Return::Whole } else { Return::Missing },
        planes: [None; 2],
    };
    let along = AlongNet {
        pieces: ohms.iter().enumerate().map(piece).collect(),
        doubts: vec![],
        assumptions: vec![],
    };
    (net, along)
}

fn target(ohms: f64) -> Target {
    Target {
        net: String::new(),
        ohms,
        tolerance: 0.1,
    }
}

const FAST: f64 = 50e-12;

/// Every millimetre takes 6 ps, as in common laminate.
fn slow(piece: &Piece) -> f64 {
    length(piece) * 6e-18
}

#[test]
fn a_line_is_held_against_its_target() {
    let mut ohms = vec![Some(50.); 20];
    ohms[3] = Some(60.);
    let good = judge(&[line(NET, &ohms, 0)], Some(&target(50.)), FAST, slow);
    assert_eq!((good.usual, good.range), (Some(50.), Some([50., 60.])));
    // The edge takes in 25 ps at once: 19 of 50 ohms and 6 of 60.
    let [low, high] = good.met.unwrap();
    assert!((low - 50.).abs() < 1e-9 && (high - (1310_f64 / 0.48).sqrt()).abs() < 1e-9);
    assert!(good.passes(&target(50.)));
    // More than that is too much, and it is one place if they touch.
    (ohms[4], ohms[5]) = (Some(60.), Some(60.));
    ohms[10] = Some(40.);
    let bad = judge(&[line(NET, &ohms, 0)], Some(&target(50.)), FAST, slow);
    assert!(!bad.passes(&target(50.)));
    // A slower edge does not mind.
    let line_met = judge(&[line(NET, &ohms, 0)], Some(&target(50.)), 300e-12, slow);
    assert!(line_met.passes(&target(50.)) && line_met.places.len() == 2);
    // Made for another impedance, it is no good however short it is.
    let short = judge(&[line(NET, &[Some(60.); 2], 0)], Some(&target(50.)), 300e-12, slow);
    assert!(short.met.unwrap()[1] < 55. && !short.passes(&target(50.)));
    let places: Vec<_> = bad.places.iter().map(|p| (p.fault, p.length, p.ohms)).collect();
    assert_eq!(places, [(Fault::High, 3e6, Some(60.)), (Fault::Low, 1e6, Some(40.))]);
    // A place without a way back comes first, and is never good.
    ohms = vec![Some(50.); 20];
    ohms[7] = None;
    let open = judge(&[line(NET, &ohms, 0)], Some(&target(50.)), FAST, slow);
    assert!(open.missing == 1e6 && open.met.unwrap().iter().all(|z| (z - 50.).abs() < 1e-9));
    assert!(!open.passes(&target(50.)));
    assert_eq!(open.places[0].fault, Fault::Missing);
    // A short partial one that hardly shows is not as bad as a long way far off.
    let mut mixed = line(NET, &[&[Some(50.); 20][..], &[Some(60.); 3]].concat(), 0);
    mixed.1.pieces[7].path = Return::Partial;
    let faults: Vec<_> = judge(&[mixed], Some(&target(50.)), FAST, slow)
        .places
        .iter()
        .map(|p| p.fault)
        .collect();
    assert_eq!(faults, [Fault::High, Fault::Partial]);
    // Without a target only the ends of the range are of interest.
    let free = judge(
        &[line(NET, &[Some(50.), Some(50.), Some(50.5), Some(45.)], 0)],
        None,
        FAST,
        slow,
    );
    let faults: Vec<_> = free.places.iter().map(|p| (p.fault, p.ohms)).collect();
    // The highest is much like the rest, so only the lowest is worth a look.
    assert_eq!(faults, [(Fault::Low, Some(45.))]);
}

#[test]
fn what_is_wrong_with_both_tracks_of_a_pair_is_said_once() {
    let mut ohms = vec![Some(45.); 20];
    ohms[7] = Some(60.);
    let mut pair = [line(NET, &ohms, 0), line(PARTNER, &ohms, 300_000)];
    let found = judge(&pair, Some(&target(90.)), FAST, slow);
    assert_eq!(found.usual, Some(90.));
    assert_eq!(found.places.len(), 1);
    assert_eq!((found.places[0].fault, found.places[0].ohms), (Fault::High, Some(120.)));
    // Where one runs without the other, that is what is wrong, and the edge meets it as well.
    assert!(found.met.unwrap()[1] < 100.);
    let part = |p: &mut Piece| (p.differential, p.apart) = (Some(140.), true);
    part(&mut pair[1].1.pieces[0]);
    // A millimetre of it is what any pin needs.
    assert_eq!(judge(&pair, Some(&target(90.)), FAST, slow).places.len(), 1);
    part(&mut pair[1].1.pieces[1]);
    let found = judge(&pair, Some(&target(90.)), FAST, slow);
    assert!(found.met.unwrap()[1] > 100.);
    assert_eq!(
        found.places.last().map(|p| (p.fault, p.net)),
        Some((Fault::Apart, PARTNER))
    );
}

#[test]
fn a_delay_that_nobody_worked_out_is_not_nought() {
    let known = Travel {
        length: 1e7,
        delay: 6e-11,
        loss: 0.05,
        unknown: 0.,
    };
    let partly = Travel {
        delay: 3e-11,
        unknown: 5e6,
        ..known
    };
    let unknown = Travel {
        delay: 0.,
        loss: 0.,
        unknown: 1e7,
        ..known
    };
    assert_eq!((unknown.known_delay(), unknown.known_loss()), (None, None));
    assert_eq!(partly.known_delay(), Some(3e-11));
    // 0.05 dB in 10 mm, and in the 5 mm that are known.
    assert!((known.known_loss().unwrap()[1] - 0.5).abs() < 1e-9);
    assert!((partly.known_loss().unwrap()[1] - 1.).abs() < 1e-9);
    assert_eq!(known.apart(&partly), (0., None));
    assert_eq!(known.apart(&known), (0., Some(0.)));
}

pub(super) fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    // The calculator waits for whoever is typing.
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
}

pub(super) fn signal(w: &Workspace, name: &str) -> Signal {
    Signal::of(&w.design.board, w.design.board.net(name).unwrap())
}

fn shows(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> (Option<Signal>, Option<f64>) {
    view.update(cx, |w, _| {
        let lines = &w.simulation.lines;
        // What is on show never belongs to another line than the one chosen.
        if let Some(found) = &lines.found {
            assert_eq!(Some(found.signal), lines.chosen);
        }
        (lines.chosen, lines.judged.usual)
    })
}

#[gpui::test]
fn the_example_shows_its_pair_and_holds_it_against_a_target(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    let usb = view.update(cx, |w, cx| {
        let usb = signal(w, "USB.D+");
        w.selection = Selection::Net(usb.partner.unwrap());
        w.simulate(ResultKind::Signals, cx);
        assert!(w.simulation.lines.step.is_some() && w.simulation.lines.found.is_none());
        usb
    });
    settle(cx);
    let (chosen, usual) = shows(&view, cx);
    assert_eq!(chosen, Some(usb));
    let usual = usual.unwrap();
    // The class of this pair is made for 90 ohms on this stack.
    assert!((75.0..110.).contains(&usual), "{usual}");
    view.update(cx, |w, cx| {
        assert_eq!(painted(w, cx), [true; 2]);
        let lines = &w.simulation.lines;
        assert!(lines.step.is_none() && lines.problems.is_empty() && lines.verdicts.is_empty());
        // The closer look gives the same figure as the way along the net.
        let look = lines.look.as_ref().unwrap();
        let z = &look.answer.as_ref().unwrap().impedance;
        let pair = z[0][0] + z[1][1] - z[0][1] - z[1][0];
        assert!((pair / look.piece.differential.unwrap() - 1.).abs() < 0.01, "{pair}");
        // Over boards as made the pair spreads round what was drawn, and the loss is at the frequency set.
        let made = look.made.as_ref().unwrap();
        let [low, high] = made.impedance.likely();
        assert!(low < made.impedance.drawn && made.impedance.drawn < high, "{made:?}");
        assert!((made.impedance.drawn / pair - 1.).abs() < 0.01, "{made:?}");
        assert_eq!(made.hertz, w.simulation.setup.signals.hertz);
        // Light takes 3.3 ps for each millimetre, and in this material about twice as long.
        let travel = lines.found.as_ref().unwrap().travel(usb.net, 1e9);
        let each = travel.delay / travel.length * 1e18;
        assert!((4.5..8.).contains(&each) && travel.loss > 0., "{travel:?}");
        let slow = lines.found.as_ref().unwrap().travel(usb.net, 1e8);
        assert!(slow.loss < travel.loss);

        w.figure_typed(Figure::Target(usb.net), "ninety", cx);
        assert!(w.simulation.setup.signals.targets.is_empty());
        w.figure_typed(Figure::Target(usb.net), &format!("{usual} Ω"), cx);
        w.figure_typed(Figure::Tolerance(usb.net), "15 %", cx);
        let found = w.target_of(usb).cloned().unwrap();
        assert_eq!((found.net.as_str(), found.tolerance), ("USB.D+", 0.15));
        assert!(w.simulation.lines.verdicts.contains_key(&usb));
        // How fast its signal rises is the line's own, and what it meets goes by that.
        let met = |w: &Workspace| w.simulation.lines.judged.met.unwrap();
        let wide = |[low, high]: [f64; 2]| high - low;
        // USB 2.0 takes at least 300 ps, and nobody has to say that these are such lines.
        assert!((w.rise_of(usb) - 300e-12).abs() < 1e-15);
        w.figure_typed(Figure::Edge(usb.net), "50", cx);
        let fast = met(w);
        w.figure_typed(Figure::Edge(usb.net), "never", cx);
        w.figure_typed(Figure::Edge(usb.net), "0", cx);
        assert_eq!(met(w), fast);
        assert!((w.rise_of(usb) - 50e-12).abs() < 1e-15);
        // A blank box goes back to what the names say.
        w.figure_typed(Figure::Edge(usb.net), "", cx);
        assert!(w.simulation.setup.signals.edges.is_empty());
        assert!((w.rise_of(usb) - 300e-12).abs() < 1e-15);
        assert_eq!(w.target_of(usb).map(|t| t.tolerance), Some(0.15));
        assert!(wide(met(w)) < wide(fast), "{:?} {fast:?}", met(w));
        let [low, high] = w.simulation.lines.judged.range.unwrap();
        assert!(low <= fast[0] && fast[1] <= high);
        // A target is for the line it was typed for, though another is on show by now.
        let other = *w.all_signals().iter().find(|s| s.partner.is_none()).unwrap();
        w.simulation.lines.chosen = Some(other);
        w.figure_typed(Figure::Tolerance(usb.net), "12", cx);
        assert_eq!(w.target_of(usb).map(|t| t.tolerance), Some(0.12));
        assert!(w.target_of(other).is_none());
        w.simulation.lines.chosen = Some(usb);
        w.figure_typed(Figure::Tolerance(usb.net), "15", cx);
        // The question for the width goes by the target.
        assert_eq!(w.width_question().map(|q| (q.paired, q.ohms)), Some((true, usual)));
    });
    settle(cx);
    view.update(cx, |w, _| {
        // On the outside it shows in 3D as it is. Inside, the other layers have to go first.
        assert!(!w.line_hides_inside());
        let inner = w.design.facts.copper[1];
        let found = Arc::get_mut(w.simulation.lines.found.as_mut().unwrap()).unwrap();
        found
            .along
            .iter_mut()
            .flat_map(|a| &mut a.1.pieces)
            .for_each(|p| p.layer = inner);
        assert!(w.line_hides_inside());
        w.simulation.lines.look.as_mut().unwrap().piece.layer = inner;
        w.show_only_its_layer();
        assert_eq!((w.board_shows.layer, w.board_shows.others), (1, OtherLayers::Hide));
        assert!(!w.line_hides_inside());
    });
    view.update(cx, |w, cx| {
        let scale = w.simulation.shown.as_ref().unwrap().scale;
        assert!((scale.lo - usual * 0.7).abs() < 1e-6 && (scale.top - usual * 1.3).abs() < 1e-6);
        let worked = w.simulation.lines.calculator.worked.as_ref().unwrap();
        let found = worked.found.as_ref().unwrap();
        assert!((found.answer.main().impedance / usual - 1.).abs() < 0.01);
        assert!(worked.curve.windows(2).all(|p| p[0].1 > p[1].1), "wider is lower");
        // A blank box takes the target away again.
        w.figure_typed(Figure::Target(usb.net), "", cx);
        assert!(w.target_of(usb).is_none() && w.simulation.lines.verdicts.is_empty());
    });
}

#[gpui::test]
fn an_overtaken_question_never_shows_its_answer(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    let (first, second) = view.update(cx, |w, cx| {
        w.simulate(ResultKind::Signals, cx);
        let first = w.simulation.lines.chosen.unwrap();
        let second = *w.all_signals().iter().find(|s| s.partner.is_none()).unwrap();
        (first, second)
    });
    // It has begun, and is overtaken in the middle.
    for _ in 0..3 {
        cx.executor().tick();
    }
    view.update(cx, |w, cx| {
        w.select(Selection::Net(second.net), true, cx);
        assert!(w.simulation.lines.found.is_none());
    });
    settle(cx);
    assert_eq!(shows(&view, cx).0, Some(second));
    // Asking about something else than signals stops it as well.
    view.update(cx, |w, cx| {
        w.select(Selection::Net(first.net), true, cx);
        w.simulate(ResultKind::Drop, cx);
        assert!(w.simulation.lines.step.is_none());
    });
    settle(cx);
    view.update(cx, |w, cx| {
        assert!(w.simulation.lines.found.is_none() && w.simulation.shown.is_none());
        w.simulate(ResultKind::Signals, cx);
    });
    settle(cx);
    assert_eq!(shows(&view, cx).0, Some(first));
    assert!(shows(&view, cx).1.is_some());
}

#[gpui::test]
fn a_line_on_show_is_worked_out_again_after_the_stackup_changes(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |w, cx| w.simulate(ResultKind::Signals, cx));
    settle(cx);
    let before = shows(&view, cx);
    assert!(before.1.is_some());
    view.update(cx, |w, cx| {
        let is_copper = |s: &ecad_model::StackLayer| matches!(s.kind, ecad_model::StackKind::Copper(_));
        let copper = w.design.board.stackup.iter().position(is_copper).unwrap();
        let to = ecad_edit::SheetSetting::Thickness(400_000);
        let sheet = ecad_edit::StackEdit::Sheet {
            sheet: copper + 1,
            to,
            mirrored: false,
        };
        assert!(w.edit(&ecad_edit::Command::Stack(sheet), cx).is_some());
    });
    settle(cx);
    // Once the edit has settled the same line is on show again, not a panel waiting to start.
    let after = shows(&view, cx);
    assert_eq!(after.0, before.0);
    assert!(after.1.is_some_and(|z| z != before.1.unwrap()), "{after:?} {before:?}");
}

#[gpui::test]
fn a_net_that_is_no_line_gets_a_plain_sentence(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |w, cx| {
        w.simulate(ResultKind::Signals, cx);
        w.select(Selection::Net(w.design.board.net("GND").unwrap()), true, cx);
    });
    settle(cx);
    view.update(cx, |w, _| {
        let lines = &w.simulation.lines;
        assert!(
            lines.problems[0].text.contains("GND is mostly copper area"),
            "{:?}",
            lines.problems
        );
        assert!(lines.found.is_none() && w.simulation.shown.is_none());
    });
}

#[gpui::test]
fn power_is_not_solved_again_for_a_target(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    view.update(cx, |w, cx| w.simulate(ResultKind::Drop, cx));
    crate::simulate::tests::solve(&view, cx);
    view.update(cx, |w, cx| {
        w.simulate(ResultKind::Signals, cx);
        let signal = w.simulation.lines.chosen.unwrap();
        w.figure_typed(Figure::Target(signal.net), "90", cx);
        w.simulate(ResultKind::Drop, cx);
        assert!(w.simulation.question.is_none());
    });
}

#[gpui::test]
#[ignore = "needs the corpus"]
fn the_usb_pair_of_a_real_board(cx: &mut TestAppContext) {
    let (dir, project) = copy_of("royalblue54L_feather", "RoyalBlue54L-Feather.kicad_pro", "signals");
    let (view, cx) = open(crate::design::open::open_design(&project).unwrap(), cx);
    let usb = view.update(cx, |w, cx| {
        w.simulate(ResultKind::Signals, cx);
        let all = w.all_signals().to_vec();
        let pairs = all.iter().filter(|s| s.partner.is_some());
        let names: Vec<String> = pairs.map(|s| w.design.net_name(s.net)).collect();
        assert!(names.iter().any(|n| n.ends_with("D+")), "{names:?}");
        w.simulation.lines.chosen.unwrap()
    });
    settle(cx);
    let (_, usual) = shows(&view, cx);
    let usual = usual.unwrap();
    // Made for 90 ohms. The makers' own tools give about that for this stack.
    assert!((70.0..115.).contains(&usual), "{usual}");
    let saved: Setup = view.update(cx, |w, cx| {
        let found = w.simulation.lines.found.clone().unwrap();
        let scale = squares::scale(&w.simulation.lines.judged, None).unwrap();
        let count: usize = squares::squares(&found, scale).iter().map(|l| l.2.len()).sum();
        assert!((100..200_000).contains(&count), "{count}");
        w.figure_typed(Figure::Target(usb.net), "90", cx);
        w.save_setup().unwrap();
        w.simulation.setup.clone()
    });
    assert_eq!(saved.signals.targets.len(), 1);
    assert_eq!(crate::design::open::open_design(&project).unwrap().setup, saved);
    fs::remove_dir_all(&dir).unwrap();
}

/// With `--nocapture` it says how long each step took and which lines have a broken way back.
#[test]
#[ignore = "needs the corpus, and its times only mean something in release on a quiet machine"]
fn every_pair_of_a_busy_board_is_worked_out() {
    let (dir, project) = copy_of(
        "jetson-agx-thor-baseboard",
        "jetson-agx-thor-baseboard.kicad_pro",
        "pairs",
    );
    let design = crate::design::open::open_design(&project).unwrap();
    let started = Instant::now();
    let pairs = signals(&design, &HashSet::new());
    println!("{} lines listed in {:?}", pairs.len(), started.elapsed());
    let pairs: Vec<Signal> = pairs.into_iter().filter(|s| s.partner.is_some()).collect();
    assert!(pairs.len() > 50, "{}", pairs.len());
    let (bench, control) = (Bench::default(), Control::default());
    let mut near = 0;
    for pair in &pairs {
        let started = Instant::now();
        let found = follow(&design.board, *pair, &bench, &control);
        let took = started.elapsed();
        let name = signal_name(&design, *pair);
        let Ok(found) = found else {
            println!("{name}: no line");
            continue;
        };
        let judged = judge(&found.along, None, FAST, |p| found.delay(p));
        let usual = judged.usual.unwrap_or(0.);
        let [missing, partial] = [judged.missing, judged.partial].map(|v| v / 1e6);
        println!("{name}: {usual:.1} ohms, {missing:.2} mm missing, {partial:.2} mm partial, {took:?}");
        near += usize::from((76.5..=110.).contains(&usual));
    }
    // PCI Express, USB, Ethernet and HDMI ask for 85 to 100 ohms, 10 % either way.
    assert!(near * 10 > pairs.len() * 8, "{near} of {}", pairs.len());
    fs::remove_dir_all(&dir).unwrap();
}
