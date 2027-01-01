//! What each tool answers, held against the engine it asks and the design itself.
//!
//! - `checks`: what the checks found; `libraries`: finding parts to build with; `circuits`: building with them;
//!   `layers`: giving the board other copper layers; `making`: parts that no library has, `modelling`: their 3D models;
//!   `pictures`: what the agent looks at; `reviewing`: what a second one says of it; `simulating`: simulating the
//!   circuit; `trying`: ways to place parts

mod checks;
mod circuits;
mod decoupling;
mod emissions;
mod layers;
mod libraries;
mod making;
#[cfg(unix)]
mod modelling;
mod pictures;
#[cfg(unix)]
mod reviewing;
mod simulating;
mod trying;

use std::sync::{Arc, Mutex, atomic::AtomicBool};

use ecad_actions::names;
use ecad_assist::Tools;
use ecad_model::{Point, to_mm};
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

use super::{ALL, Known, Makers, Reader, Step, shortened, writing::trimmed};
use crate::{
    assistant::conversation::State,
    checks::count_on_board,
    design::Design,
    example,
    grids::MeasuredFrom,
    simulate::{Simulation, worst},
    workspace::{Workspace, tests::open},
};

/// What the tools told of their steps.
type Told = Arc<Mutex<Vec<(Step, State)>>>;

/// The tools for the example design, and the steps they tell of.
fn tools(cx: &mut TestAppContext) -> (Reader, Arc<Known>, Told) {
    tools_for(example::design(), cx)
}

fn tools_for(design: Design, cx: &mut TestAppContext) -> (Reader, Arc<Known>, Told) {
    let (view, cx) = open(design, cx);
    reader_of(&view, cx)
}

/// The tools for the design that is open in a window.
fn reader_of(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> (Reader, Arc<Known>, Told) {
    let known = Arc::new(view.update(cx, |this, _| this.known()));
    let steps = Arc::new(Mutex::new(vec![]));
    let told = steps.clone();
    let reader = Reader {
        tell: Box::new(move |step, state| told.lock().unwrap().push((step, state))),
        ..Reader::alone(Arc::new(Mutex::new(Some(known.clone()))), Arc::default())
    };
    (reader, known, steps)
}

/// The figure before some words, such as " mm" or " mV lost".
fn figure_before(text: &str, words: &str) -> f64 {
    let before = &text[..text.find(words).unwrap_or_else(|| panic!("no{words} in {text}"))];
    let start = before
        .rfind(|c: char| !c.is_ascii_digit() && c != '.')
        .map_or(0, |at| at + 1);
    before[start..].parse().unwrap()
}

#[gpui::test]
fn each_tool_says_what_it_needs_and_takes_nonsense(cx: &mut TestAppContext) {
    let (reader, ..) = tools(cx);
    for (tool, _) in ALL {
        let tool = tool();
        for need in tool.needs {
            assert!(tool.takes.get(need).is_some(), "{}: {need}", tool.name);
        }
        // Given nothing or nonsense, it answers with words and doesn't fall over.
        for given in [
            json!({}),
            json!(null),
            json!({ "parts": 3, "of": [], "from": {}, "loads": "x" }),
        ] {
            if tool.name != "run_checks" {
                let answer = reader.call(tool.name, &given);
                assert!(answer.is_ok_and(|text| !text.is_empty()) || !tool.needs.is_empty());
            }
        }
    }
    assert!(reader.call("write", &json!({})).unwrap_err().contains("write"));
}

#[gpui::test]
fn the_overview_counts_what_the_design_holds(cx: &mut TestAppContext) {
    let (reader, known, _) = tools(cx);
    let text = reader.call("overview", &json!({})).unwrap();
    let facts = &known.design.facts;
    assert_eq!(figure_before(&text, " parts") as usize, facts.part_list.len(), "{text}");
    assert_eq!(figure_before(&text, " nets") as usize, facts.net_list.len(), "{text}");
}

#[gpui::test]
fn a_distance_is_the_one_between_the_pads(cx: &mut TestAppContext) {
    let (reader, known, steps) = tools(cx);
    let pins = &known.design.net(names::net(&known.design.board, "VDD").unwrap()).pins;
    let pad = |(part, pad): (usize, usize)| {
        let part = &known.design.board.footprints[part];
        let pad = &part.pads[pad];
        (format!("{}.{}", part.reference(), pad.number), part.place.apply(pad.at))
    };
    let (from, a) = pad(pins[0]);
    let (to, b) = pins
        .iter()
        .map(|pin| pad(*pin))
        .find(|(name, _)| *name != from)
        .unwrap();
    let text = reader.call("measure", &json!({ "from": [from], "to": to })).unwrap();
    assert!(
        (figure_before(&text, " mm") - a.distance(b) / 1e6).abs() < 0.006,
        "{text}"
    );
    assert!(text.contains("on VDD"), "{text}");
    let told = steps.lock().unwrap();
    assert_eq!(
        told.iter().map(|(_, state)| *state).collect::<Vec<_>>(),
        [State::Running, State::Done]
    );
    assert_eq!(told[0].0.id, told[1].0.id);
    assert_eq!(told[1].0.told(told[1].1), format!("Measured {from} to {to}"));
}

#[gpui::test]
fn the_pins_of_a_part_are_those_on_the_board(cx: &mut TestAppContext) {
    let (reader, known, _) = tools(cx);
    let part = &known.design.board.footprints[known.part("U1").unwrap()];
    let all = reader.call("read_parts", &json!({ "parts": ["U1"] })).unwrap();
    for pad in part.pads.iter().filter(|pad| !pad.number.is_empty()) {
        let start = format!("- U1.{} ", pad.number);
        let line = all
            .lines()
            .find(|line| line.starts_with(&start))
            .unwrap_or_else(|| panic!("{start}"));
        let place = known.at(ecad_rules::shape::pad_centre(pad, &part.place));
        let says = format!("net {}", known.net_name(pad.net));
        assert!(
            line.contains(&says) && (pad.net == ecad_model::NetId::NONE || line.contains(&place)),
            "{line}"
        );
    }
    let one = &part.pads[0].number;
    let some = reader
        .call("read_parts", &json!({ "parts": "U1", "pins": [&**one] }))
        .unwrap();
    assert_eq!(some.lines().filter(|line| line.starts_with("- ")).count(), 1, "{some}");
}

#[gpui::test]
fn places_are_given_as_they_are_read_wherever_the_window_measures_from(cx: &mut TestAppContext) {
    let (view, cx) = open(example::design(), cx);
    let words = view.update(cx, |this, _| {
        assert!(!this.now_in_words().contains("measures"));
        this.settings.grids.measured_from = MeasuredFrom::Grid;
        Arc::make_mut(&mut this.design).board.grid_origin = Some(Point::mm(30., 20.));
        this.now_in_words()
    });
    assert!(words.contains("measures the board from x 30, y 20 mm"), "{words}");
    let (reader, known, _) = reader_of(&view, cx);
    let at = |text: &str| -> Vec<f64> {
        let line = text.lines().find(|line| line.starts_with("On the")).unwrap();
        let place = line.split(", turned").next().unwrap();
        [", y ", " mm"].map(|words| figure_before(place, words)).to_vec()
    };
    let read = || at(&reader.call("read_parts", &json!({ "parts": ["U1"] })).unwrap());
    let first = read();
    let place = known.design.board.footprints[known.design.facts.part_of["U1"]].place.at;
    assert!((first[0] - to_mm(place.x)).abs() < 0.01, "{first:?}");
    let part = json!({ "part": "U1", "x_mm": first[0] + 5., "y_mm": first[1] });
    reader.call("move_parts", &json!({ "parts": [part] })).unwrap();
    let moved = read();
    assert!((moved[0] - first[0] - 5.).abs() < 0.02 && (moved[1] - first[1]).abs() < 0.02);
}

#[gpui::test]
fn a_net_has_the_pins_and_the_length_the_tables_give(cx: &mut TestAppContext) {
    let (reader, known, _) = tools(cx);
    let net = names::net(&known.design.board, "USB.D+").unwrap();
    let text = reader.call("read_nets", &json!({ "nets": ["USB.D+"] })).unwrap();
    assert_eq!(
        figure_before(&text, " pin") as usize,
        known.design.net(net).pins.len(),
        "{text}"
    );
    let long = known.connections.as_ref().unwrap().length_of(net).total() as f64 / 1e6;
    assert!((figure_before(&text, " mm, of which") - long).abs() < 0.006, "{text}");
}

#[gpui::test]
fn a_rule_of_the_net_itself_counts_before_its_class(cx: &mut TestAppContext) {
    let mut design = example::design();
    let rule = r#"(version 1) (rule "x" (condition "A.NetName == 'VDD'") (constraint track_width (min 1.23mm)))"#;
    let mut settings = design.demands.board.clone().unwrap();
    settings.custom_rules = Some(rule.into());
    Arc::make_mut(&mut design.demands).board = Ok(settings);
    let (reader, ..) = tools_for(design, cx);
    let of = |net: &str| reader.call("read_nets", &json!({ "nets": [net] })).unwrap();
    assert!(
        of("VDD").contains("track width min 1.23 mm (this net)"),
        "{}",
        of("VDD")
    );
    let other = of("USB.D+");
    assert!(!other.contains("this net") && other.contains("(net class "), "{other}");
}

#[gpui::test]
fn the_checks_find_what_the_table_finds(cx: &mut TestAppContext) {
    let (reader, known, steps) = tools(cx);
    let text = reader.call("run_checks", &json!({ "of": "board" })).unwrap();
    let (errors, warnings) = count_on_board(&known.design).unwrap();
    assert_eq!(figure_before(&text, " error") as usize, errors, "{text}");
    assert_eq!(figure_before(&text, " warning") as usize, warnings, "{text}");
    let kinds = text
        .lines()
        .filter(|line| line.starts_with("- ") && line.contains("): "));
    let sum: usize = kinds
        .map(|line| line.rsplit(' ').next().unwrap().parse::<usize>().unwrap())
        .sum();
    assert_eq!(sum, errors + warnings, "{text}");
    assert!(steps.lock().unwrap()[1].0.checked.is_some());
}

#[gpui::test]
fn the_voltage_lost_is_the_solvers(cx: &mut TestAppContext) {
    let (reader, known, steps) = tools(cx);
    let text = reader.call("simulate", &json!({ "what": "drop" })).unwrap();
    let setup = Simulation::new(&known.design).loaded(&known.design).unwrap();
    assert!(!setup.parts.is_empty(), "the copper is warm");
    let drop = worst(&known.design, &setup, None, &AtomicBool::default()).drop.unwrap();
    let first = text.lines().find(|line| line.contains("mV lost")).unwrap();
    assert!(
        text.contains(&format!(" mV lost ({} %)", trimmed(drop.share() * 100., 2))),
        "{drop:?}, {text}"
    );
    assert_eq!(
        format!("{} mV", figure_before(first, " mV lost")),
        steps.lock().unwrap()[1].0.figure
    );
    assert!(!text.contains("given for this question"), "{text}");
}

#[gpui::test]
fn a_load_given_with_a_question_is_not_kept(cx: &mut TestAppContext) {
    let (reader, known, _) = tools(cx);
    let before = known.setup.clone();
    let load = |amps: Value| {
        let load = json!({ "part": "U1", "net": "VDD", "amps": amps });
        reader.call("simulate", &json!({ "what": "drop", "loads": [load] }))
    };
    let took = |text: &str| {
        let line = text
            .lines()
            .find(|line| line.starts_with("- U1 on VDD"))
            .unwrap()
            .to_owned();
        (figure_before(&line, " A,"), figure_before(&line, " mV lost"))
    };
    let (once, twice) = (load(json!(0.5)).unwrap(), load(json!(1)).unwrap());
    assert!(once.contains("given for this question"), "{once}");
    assert_eq!((took(&once).0, took(&twice).0), (0.5, 1.));
    assert!(took(&twice).1 > took(&once).1);
    assert!(known.setup == before);
    for wrong in [json!(0), json!(-1), json!("lots")] {
        assert!(load(wrong).unwrap_err().contains("above 0"));
    }
}

#[gpui::test]
fn what_is_not_there_is_said_with_what_to_do(cx: &mut TestAppContext) {
    let (reader, _, steps) = tools(cx);
    let part = reader.call("read_parts", &json!({ "parts": ["U99"] })).unwrap_err();
    assert!(part.contains("no part U99") && part.contains("U1"), "{part}");
    let net = reader.call("read_nets", &json!({ "nets": ["NOPE"] })).unwrap_err();
    assert!(net.contains("no net NOPE") && net.contains("find"), "{net}");
    let told = steps.lock().unwrap();
    let words: Vec<String> = told.iter().map(|(step, state)| step.told(*state)).collect();
    assert_eq!(
        words,
        ["Reading U99", "Couldn't read U99", "Reading NOPE", "Couldn't read NOPE"]
    );
}

#[gpui::test]
fn only_what_the_design_holds_is_a_name(cx: &mut TestAppContext) {
    let (_, known, _) = tools(cx);
    let pin = format!(
        "U1.{}",
        known.design.board.footprints[known.part("U1").unwrap()].pads[0].number
    );
    assert!(known.is_name("U1", false) && known.is_name(&pin, false));
    assert!(!known.is_name("U99", true) && !known.is_name("U1.no", true));
    assert!(known.is_name("VDD", true) && !known.is_name("VDD", false));
}

#[test]
fn a_long_answer_ends_at_a_line_and_says_so() {
    let long = "°C and more\n".repeat(4000);
    let cut = shortened(long);
    assert!(cut.len() < super::MOST + 100);
    assert!(cut.ends_with("Ask for less at a time to see the rest."));
    assert!(cut.lines().rev().skip(1).all(|line| line == "°C and more"));
}

#[gpui::test]
fn after_an_action_the_tools_read_the_draft(cx: &mut TestAppContext) {
    let (reader, known, _) = tools(cx);
    let tracks = |reader: &Reader| {
        let known = reader.bench.lock().unwrap().reading(&known).unwrap();
        known.design.board.tracks.len()
    };
    let before = known.design.board.tracks.len();
    let undo = || reader.call("undo_action", &json!({}));
    assert!(undo().unwrap_err().starts_with("There is no draft."));
    // What can't be done begins no draft.
    assert!(reader.call("unroute", &json!({ "nets": "nowhere" })).is_err());
    assert!(reader.bench.lock().unwrap().offer().is_none());

    let text = reader.call("unroute", &json!({ "nets": "VDD" })).unwrap();
    assert!(text.contains("Draft with 1 step: "), "{text}");
    assert!(tracks(&reader) < before);
    let net = reader.call("read_nets", &json!({ "nets": ["VDD"] })).unwrap();
    assert_ne!(net, {
        Reader::alone(reader.known.clone(), Arc::default())
            .call("read_nets", &json!({ "nets": ["VDD"] }))
            .unwrap()
    });
    let offer = reader.bench.lock().unwrap().offer().unwrap();
    assert_eq!((offer.said.len(), offer.commands.len()), (1, 1));
    assert_eq!(offer.now.checks.design().board.tracks.len(), before);
    assert_eq!(offer.after.checks.design().board.tracks.len(), tracks(&reader));

    assert!(undo().unwrap().starts_with("Took back unroute"));
    assert_eq!(tracks(&reader), before);
    assert!(reader.bench.lock().unwrap().offer().is_none());
    reader.call("unroute", &json!({ "nets": "VDD" })).unwrap();
    reader.call("discard_draft", &json!({})).unwrap();
    assert_eq!(tracks(&reader), before);
}

#[gpui::test]
fn a_draft_can_be_of_the_schematic(cx: &mut TestAppContext) {
    let (reader, known, _) = tools(cx);
    let set = |given: Value| reader.call("set_fields", &json!({ "parts": given }));
    let read = |part: &str| reader.call("read_parts", &json!({ "parts": [part] })).unwrap();
    assert!(
        set(json!({ "R99": { "Value": "1k" } }))
            .unwrap_err()
            .starts_with("There is no part R99. There are R1")
    );
    assert!(
        set(json!({ "R1": { "Reference": "R2" } }))
            .unwrap_err()
            .contains("keeps its reference")
    );
    assert!(set(json!({ "R1": "1k" })).unwrap_err().contains("fields by reference"));

    let said = set(json!({ "R1": { "Value": "4k99", "MPN": "ERJ-3" } })).unwrap();
    assert!(
        said.starts_with("Set R1 to 4k99, MPN of R1 to ERJ-3.\nDraft with 1 step"),
        "{said}"
    );
    assert_eq!(
        set(json!({ "R1": { "Value": "4k99" } })).unwrap_err(),
        "They say that already."
    );
    let offer = reader.bench.lock().unwrap().offer().unwrap();
    assert!(offer.commands.is_empty());
    let sheets = offer.sheets.unwrap();
    let change = ecad_edit::schematic::Change::between(&known.design.schematic, &sheets);
    assert_eq!(
        (change.added.len(), change.changed.len(), change.removed.len()),
        (0, 1, 0)
    );

    let now = read("R1");
    assert!(now.starts_with("R1: 4k99") && now.contains("MPN: ERJ-3"), "{now}");
    assert!(now.contains("The board isn't updated yet. It has value "), "{now}");
    reader.call("undo_action", &json!({})).unwrap();
    assert!(reader.bench.lock().unwrap().offer().is_none());
    let was = read("R1");
    assert!(!was.contains("4k99") && !was.contains("isn't updated"), "{was}");
}

/// Every question carries the list of tools, so it has to stay small.
#[gpui::test]
fn the_list_of_tools_is_short(cx: &mut TestAppContext) {
    let (reader, ..) = tools(cx);
    let its = Reader::alone(reader.known.clone(), reader.bench.clone());
    let makers = Some(Arc::new(Makers::new(
        Default::default(),
        "claude".into(),
        Default::default(),
        its,
    )));
    let list = Reader { makers, ..reader }.list();
    let letters = |tool: &ecad_assist::Tool| tool.name.len() + tool.about.len() + tool.takes.to_string().len();
    let all: usize = list.iter().map(letters).sum();
    assert!(all < 28_500, "{all} letters in {} tools", list.len());
    let names: std::collections::BTreeSet<_> = list.iter().map(|tool| tool.name).collect();
    assert_eq!(names.len(), list.len());
}

#[gpui::test]
fn the_ground_needs_no_loads(cx: &mut TestAppContext) {
    let (reader, known, steps) = tools(cx);
    let text = reader.call("simulate", &json!({ "what": "ground" })).unwrap();
    let lines = ecad_check::ground::lines(&known.design.board);
    assert!(text.starts_with(&lines.join("\n")), "{text}");
    let told = steps.lock().unwrap();
    assert_eq!(told[0].0.told(told[0].1), "Solving the ground");
}

#[gpui::test]
fn the_switching_loops_come_with_a_picture_of_the_largest(cx: &mut TestAppContext) {
    let (reader, ..) = tools_for(crate::simulate::tests_loops::converters(), cx);
    let answer = reader.answer("simulate", &json!({ "what": "loops" })).unwrap();
    let line = |name: &str| answer.text.lines().find(|line| line.starts_with(name)).unwrap();
    let [near, far] = ["- U1: ", "- U2: "].map(|name| figure_before(line(name), "\u{a0}nH"));
    assert!(near < far, "{}", answer.text);
    assert!(line("- U1: ").contains("C1 with 100 % of the current"));
    assert!(answer.text.contains("the loop at U2 runs on F.Cu"), "{}", answer.text);
    assert!(!answer.pictures.is_empty());
}
