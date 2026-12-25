//! Routes and drags among copper laid at random, and has the design rule check look at each. Some pads and vias there
//! look different on some layers or are drilled out again on others, some vias keep their net, and some parts tie nets
//! together or join their pads inside.

#[path = "../../check/tests/dice/mod.rs"]
mod dice;
#[allow(dead_code)]
#[path = "../../check/tests/random/mod.rs"]
mod random;
#[path = "../../check/tests/sketch/mod.rs"]
mod sketch;

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use dice::Dice;
use ecad_check::drc::{Checked, Finding, Kind, Progress};
use ecad_connect::Connectivity;
use ecad_edit::Command;
use ecad_model::*;
use ecad_route::*;
use ecad_rules::{ItemId, Rules};

const BOARDS: u64 = 150;

struct Bench {
    board: Board,
    checked: Checked,
    joined: Connectivity,
}

impl Bench {
    /// A board without areas, as those give way, and with less copper than would fill it.
    fn new(parts: &Board, settings: &DesignSettings, dice: &mut Dice) -> Self {
        let mut board = random::board(parts, Point::ZERO, dice);
        board.zones = Arc::default();
        Arc::make_mut(&mut board.tracks).truncate(8);
        Arc::make_mut(&mut board.vias).truncate(6);
        let checked = Checked::new(Rules::new(&board, settings, sketch::no_text), &Progress::default());
        Self {
            joined: Connectivity::new(&board),
            checked: checked.unwrap(),
            board,
        }
    }

    /// The same without anything that is a short, as copper then counts as part of another net.
    fn without_shorts(mut self) -> Self {
        loop {
            let findings = self.checked.findings().into_iter();
            let shorts = findings.filter(|f| matches!(f.kind, Kind::Short | Kind::TracksCrossing));
            let bad: HashSet<ItemId> = shorts.flat_map(|finding| finding.items).collect();
            if bad.is_empty() {
                return self;
            }
            let part = |id: &ItemId| match *id {
                ItemId::Pad(part, _) | ItemId::FootprintShape(part, _) => Some(part),
                _ => None,
            };
            let parts: HashSet<u32> = bad.iter().filter_map(part).collect();
            let mut n = 0..;
            Arc::make_mut(&mut self.board.tracks).retain(|_| !bad.contains(&ItemId::Track(n.next().unwrap())));
            let mut n = 0..;
            Arc::make_mut(&mut self.board.vias).retain(|_| !bad.contains(&ItemId::Via(n.next().unwrap())));
            let mut n = 0..;
            Arc::make_mut(&mut self.board.footprints).retain(|_| !parts.contains(&n.next().unwrap()));
            self.go_back();
        }
    }

    fn world(&self) -> Arc<World> {
        Arc::new(World::new(Arc::new(self.checked.rules().after(&self.board))))
    }

    /// What the checks say of what a command lays. The board stays as it is.
    fn wrong_after(&mut self, command: &Command) -> Vec<Finding> {
        let outcome = command.on(&self.board).unwrap();
        assert!(self.checked.update(&outcome.board, &Progress::default()));
        self.joined.update(&outcome.board);
        let is_new = |item: &ItemId| match *item {
            ItemId::Track(n) => outcome.change.added.contains(&ecad_edit::Item::Track(n)),
            ItemId::Via(n) => outcome.change.added.contains(&ecad_edit::Item::Via(n)),
            _ => false,
        };
        let findings = self.checked.findings().into_iter();
        // Passing copper of its own net closely can leave a thin neck between the two.
        let findings = findings.filter(|f| f.items.iter().any(is_new) && f.kind != Kind::ConnectionWidth);
        findings.collect()
    }

    fn go_back(&mut self) {
        assert!(self.checked.update(&self.board, &Progress::default()));
        self.joined.update(&self.board);
    }

    /// The middle of a pad or via, or the start of a track.
    fn some_place(&self, dice: &mut Dice) -> Point {
        let board = &self.board;
        let vias = board.vias.iter().map(|via| via.at);
        let tracks = board.tracks.iter().map(|track| match track.shape {
            TrackShape::Line { start, .. } => start,
            TrackShape::Arc(arc) => arc.start,
        });
        let pads = board.footprints.iter();
        let pads = pads.flat_map(|part| part.pads.iter().map(|pad| part.place.apply(pad.at)));
        let places: Vec<Point> = vias.chain(tracks).chain(pads).collect();
        places[dice.below(places.len())]
    }

    fn some_layer(&self, dice: &mut Dice) -> LayerId {
        self.board.copper().nth(dice.below(4)).unwrap()
    }

    fn some_mode(dice: &mut Dice) -> Mode {
        [Mode::WalkAround, Mode::WalkAround, Mode::Stop][dice.below(3)]
    }
}

fn each_board(change: fn(Bench) -> Bench, mut look: impl FnMut(&mut Bench, &mut Dice, u64)) {
    let (parts, settings) = random::parts();
    for seed in 0..BOARDS {
        let mut dice = Dice(seed);
        let mut bench = change(Bench::new(&parts, &settings, &mut dice));
        for _ in 0..12 {
            look(&mut bench, &mut dice, seed);
        }
    }
}

#[test]
fn what_is_routed_by_hand_is_never_faulted() {
    let (mut laid, mut with_via, mut wrong) = (0, 0, Vec::new());
    each_board(
        |bench| bench,
        |bench, dice, seed| {
            let options = Options {
                mode: Bench::some_mode(dice),
                ..Options::on(bench.some_layer(dice))
            };
            let from = bench.some_place(dice);
            let Ok(mut route) = Route::start(bench.world(), from, options) else {
                return;
            };
            for _ in 0..3 {
                route.move_to(from + dice.step(3_000_000));
                if dice.below(2) == 0 {
                    let through = [Through::All, Through::Between][dice.below(2)];
                    route.change_layer(bench.some_layer(dice), through);
                }
                route.fix();
            }
            let Some(command) = route.command() else { return };
            laid += 1;
            with_via += usize::from(!route.preview().fixed.vias.is_empty());
            for finding in bench.wrong_after(&command) {
                wrong.push(format!("board {seed}, from {from:?}: {finding:?}"));
            }
            bench.go_back();
        },
    );
    println!("{laid} routes, {with_via} with a via");
    assert!(wrong.is_empty(), "{} of {laid}:\n{}", wrong.len(), wrong.join("\n"));
    assert!(laid > 400 && with_via > 100, "{laid} and {with_via}");
}

#[test]
fn what_finishes_by_itself_is_joined_and_never_faulted() {
    let (mut laid, mut wrong) = (0, Vec::new());
    each_board(Bench::without_shorts, |bench, dice, seed| {
        let from = bench.some_place(dice);
        let Ok(mut route) = Route::start(bench.world(), from, Options::on(bench.some_layer(dice))) else {
            return;
        };
        if route.finish(&bench.joined, &Arc::new(AtomicBool::new(false))).is_err() {
            return;
        }
        let Some(command) = route.command() else { return };
        laid += 1;
        let missing = bench.joined.missing_on(route.net());
        for finding in bench.wrong_after(&command) {
            wrong.push(format!("board {seed}, from {from:?}: {finding:?}"));
        }
        let still = bench.joined.missing_on(route.net());
        if still >= missing {
            wrong.push(format!(
                "board {seed}, from {from:?}: {missing} were missing and {still} are"
            ));
        }
        bench.go_back();
    });
    println!("{laid} routes");
    assert!(wrong.is_empty(), "{} of {laid}:\n{}", wrong.len(), wrong.join("\n"));
    assert!(laid > 200, "{laid}");
}

#[test]
fn what_is_dragged_is_never_faulted() {
    let (mut laid, mut vias, mut wrong) = (0, 0, Vec::new());
    each_board(
        |bench| bench,
        |bench, dice, seed| {
            let options = DragOptions {
                layer: bench.some_layer(dice),
                mode: Bench::some_mode(dice),
                reach: 0,
            };
            let from = bench.some_place(dice);
            let Ok(mut drag) = Drag::start(bench.world(), from, options) else {
                return;
            };
            let dragged = drag.move_to(from + dice.step(1_500_000));
            let Some(command) = drag.command() else { return };
            // What was wrong before may stay so.
            let is_replaced = |item: &ItemId| match *item {
                ItemId::Track(n) => dragged.replaced.contains(&ecad_edit::Item::Track(n)),
                ItemId::Via(n) => dragged.replaced.contains(&ecad_edit::Item::Via(n)),
                _ => false,
            };
            let findings = bench.checked.findings();
            if findings.iter().any(|f| f.items.iter().any(is_replaced)) {
                return;
            }
            laid += 1;
            vias += dragged.laid.vias.len();
            let net = dragged.laid.tracks.first().map(|track| track.net);
            let missing = net.map(|net| bench.joined.missing_on(net));
            for finding in bench.wrong_after(&command) {
                wrong.push(format!("board {seed}, from {from:?}: {finding:?}"));
            }
            let still = net.map(|net| bench.joined.missing_on(net));
            if still > missing {
                wrong.push(format!(
                    "board {seed}, from {from:?}: {missing:?} were missing and {still:?} are"
                ));
            }
            bench.go_back();
        },
    );
    println!("{laid} drags, {vias} of vias");
    assert!(wrong.is_empty(), "{} of {laid}:\n{}", wrong.len(), wrong.join("\n"));
    assert!(laid > 100 && vias > 30, "{laid} and {vias}");
}
