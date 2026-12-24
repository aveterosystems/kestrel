//! Takes the tracks of nets on real boards away and lays them again, and has the design rule check and the
//! connections looked at after each.
//!
//! Run it with `cargo test --release -p ecad-route --test corpus -- --ignored --nocapture`.
//! `ROUTE_BOARD=video,vme` looks at boards with one of these words in their path alone, `ROUTE_NETS=50` at so
//! many nets of each. `ROUTE_TELL=1` names every route that did not arrive, and `ROUTE_SAVE=folder` saves the
//! board after each route there.

mod replay;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use ecad_connect::Line;
use ecad_model::*;
use ecad_route::{Corners, *};
use replay::pointer::{Places, Went, follow};
use replay::report::Report;
use replay::*;

#[test]
#[ignore = "needs the KiCad corpus"]
fn nets_of_real_boards_can_be_laid_again() {
    let nets = number("ROUTE_NETS", 25);
    let (mut all, mut wrong) = (Report::default(), 0);
    for path in demos() {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let mut trial = Trial {
            bench: Bench::load(&path),
            dice: Dice(nets as u64 + name.len() as u64),
            report: Report::default(),
            name,
            net: NetId::NONE,
            wrong: 0,
        };
        let mut choice = trial.bench.nets();
        for _ in 0..nets.min(choice.len()) {
            trial.net = choice.swap_remove(trial.dice.below(choice.len()));
            // So that one net does not depend on how it went for another.
            trial.dice = Dice(u64::from(trial.net.0));
            trial.lay_net_again();
        }
        trial.report.print(&trial.name);
        all.add(trial.report);
        wrong += trial.wrong;
    }
    all.print("All");
    assert_eq!(wrong, 0, "routes with something wrong");
}

/// One board, and one net of it at a time.
struct Trial {
    bench: Bench,
    dice: Dice,
    report: Report,
    name: String,
    net: NetId,
    wrong: usize,
}

impl Trial {
    /// The first way as it was, and the rest straight to where it leads.
    fn lay_net_again(&mut self) {
        let whole = self.bench.board.clone();
        let sizes = self.sizes();
        let pads = self.bench.pads_of(self.net);
        let way = way_from(&self.bench, pads[self.dice.below(pads.len())]);
        self.bench.go_to(self.bench.without(self.net));
        if let Some(way) = way {
            self.lay("along the old way", &way, &sizes);
        }
        for _ in 0..3 {
            let lines: Vec<_> = self.bench.joined.lines_of(self.net).collect();
            let Some(&line) = lines.get(self.dice.below(lines.len())) else {
                break;
            };
            let (what, places) = straight(&self.bench, line);
            self.lay(what, &places, &sizes);
        }
        self.bench.go_to(whole);
    }

    /// As the board has them, which may be less than the class asks for but never less than is allowed.
    fn sizes(&self) -> Options {
        let (board, net) = (&self.bench.board, self.net);
        let vias = board.vias.iter().filter(|v| v.net == net);
        Options {
            width: board.tracks.iter().filter(|t| t.net == net).map(|t| t.width).min(),
            via: vias.map(|v| (v.size, v.drill)).min(),
            ..Options::on(LayerId(0))
        }
    }

    fn lay(&mut self, what: &str, places: &Places, sizes: &Options) {
        let options = self.way_of_working(sizes);
        let told = format!("{what}, {}", how(&options));
        let world = timed(|| self.bench.world());
        self.report.worlds.push(world.time);
        let Some(mut went) = follow(&world.result, places, options, &mut self.dice) else {
            self.report.count("could not start", false);
            return;
        };
        self.report.starts.push(went.start);
        self.report.moves.append(&mut went.moves);
        self.report.count(&told, went.arrived);
        if went.arrived || self.finish(&mut went, &told, places) {
            self.check(&went.route, &told, places);
        }
    }

    /// Starts again and leaves the rest to the route itself.
    fn finish(&mut self, went: &mut Went, told: &str, places: &Places) -> bool {
        self.save(&went.route, told, places, "-short");
        while went.route.take_back() {}
        let stop = Arc::new(AtomicBool::new(false));
        let done = timed(|| went.route.finish(&self.bench.joined, &stop));
        self.report.finishes.push(done.time);
        self.report.count("finishing after that", done.result.is_ok());
        if std::env::var_os("ROUTE_TELL").is_some() {
            println!("{}: did not arrive, then {:?}", self.told(told, places), done.result);
        }
        done.result.is_ok()
    }

    /// Lays it, and says what is wrong with it.
    fn check(&mut self, route: &Route, told: &str, places: &Places) {
        self.save(route, told, places, "");
        let missing = self.bench.joined.missing_on(self.net);
        let findings = self.bench.lay(&route.command().expect("something to lay"));
        for finding in &findings {
            println!("{}: {finding:?}", self.told(told, places));
        }
        let still = self.bench.joined.missing_on(self.net);
        if still >= missing {
            println!("{}: {missing} were missing and {still} are", self.told(told, places));
        }
        self.wrong += findings.len() + usize::from(still >= missing);
    }

    /// Saves the board as it would be with the route, for a look or for KiCad.
    fn save(&self, route: &Route, told: &str, places: &Places, mark: &str) {
        let folder = std::env::var_os("ROUTE_SAVE").map(std::path::PathBuf::from);
        let (Some(folder), Some(command)) = (folder, route.command()) else {
            return;
        };
        let file = format!("{}-{}{mark}.kicad_pcb", self.name, self.report.starts.len());
        println!("{}: saved as {file}", self.told(told, places));
        let board = command.on(&self.bench.board).expect("a command that fits").board;
        self.bench.save(&board, &folder.join(file));
    }

    fn told(&self, what: &str, places: &Places) -> String {
        let (from, to) = (places[0].0, places[places.len() - 1].0);
        let mm = |p: Point| format!("({:.2}, {:.2})", to_mm(p.x), to_mm(p.y));
        let net = &self.bench.board.nets[self.net.0 as usize].name;
        format!("{}, {net}, {} to {}, {what}", self.name, mm(from), mm(to))
    }

    /// Mostly as most people work.
    fn way_of_working(&mut self, sizes: &Options) -> Options {
        let corners = match self.dice.below(10) {
            0 => Corners::Ninety,
            1 => Corners::Free,
            2 | 3 => Corners::Rounded,
            _ => Corners::FortyFive,
        };
        let is_stopping = self.dice.below(6) == 0;
        Options {
            corners,
            mode: if is_stopping { Mode::Stop } else { Mode::WalkAround },
            ..sizes.clone()
        }
    }
}

/// Straight along a line of the ratsnest, with a change of layers in its middle when its ends have none in common.
fn straight(bench: &Bench, line: Line) -> (&'static str, Vec<(Point, Option<LayerId>)>) {
    let (from, to) = (bench.layers_of(line.from.item), bench.layers_of(line.to.item));
    let (a, b) = (line.from.at, line.to.at);
    if let Some(layer) = from.iter().find(|&layer| to.contains(layer)) {
        return ("straight there", vec![(a, Some(layer)), (b, Some(layer))]);
    }
    let middle = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
    let (first, last) = (from.iter().next(), to.iter().next());
    let places = vec![(a, first), (middle, first), (b, last)];
    ("straight there with a via", places)
}

fn how(options: &Options) -> &'static str {
    match (options.mode, options.corners) {
        (Mode::Stop, _) => "stopping",
        (_, Corners::FortyFive | Corners::Rounded) => "walking at 45 degrees",
        (_, Corners::Ninety) => "walking at 90 degrees",
        _ => "walking at any angle",
    }
}
