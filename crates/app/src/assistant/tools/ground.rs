//! How whole the ground is: what runs on its layer, the cuts in it and which return currents go round them.

use ecad_check::ground::{Cut, Ground, Return, Run};

use super::{
    Answer, Known,
    writing::{listed, mm, trimmed},
};
use crate::background::on_few_cores;

/// How many of the worst of each are listed.
const PLACES: usize = 8;

pub(super) fn answer(known: &Known) -> Answer {
    let ground = on_few_cores(|| Ground::of(&known.design.board));
    let mut out = ground.lines(&known.design.board);
    let mut list = |title: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            out.push(title.to_owned());
            out.extend(lines);
        }
    };
    let runs = ground.runs.iter().take(PLACES).map(|run| run_line(known, run));
    list("Tracks on the ground layer, longest first:", runs.collect());
    let cuts = ground.cuts.iter().take(PLACES).map(|cut| cut_line(known, cut));
    list("Cuts in it, longest first:", cuts.collect());
    let returns = ground.returns.iter().take(PLACES).map(|back| return_line(known, back));
    list(
        "How much further return currents go round cuts, worst first:",
        returns.collect(),
    );
    if !ground.returns.is_empty() {
        out.push(format!("All of them together: {} further.", rounded(ground.extra())));
    }
    if ground.is_filled {
        out.push(
            "No standard gives a limit for these. Compare them with another layout of this board: shorter tracks and \
             cuts on the ground layer are better."
                .to_owned(),
        );
    }
    Answer {
        text: out.join("\n"),
        figure: match ground.is_filled {
            true => format!("{} % longer", trimmed(ground.longer * 100.0, 1)),
            false => String::new(),
        },
        ..Answer::default()
    }
}

fn run_line(known: &Known, run: &Run) -> String {
    let [from, to] = run.ends.map(|end| known.at(end));
    let (net, layer) = (known.net_name(run.net), known.design.layer_name(run.layer));
    format!("- {net}: {} on {layer} from {from} to {to}", rounded(run.length))
}

fn cut_line(known: &Known, cut: &Cut) -> String {
    let [from, to] = cut.ends.map(|end| known.at(end));
    let by = match cut.nets.is_empty() {
        true => String::new(),
        false => format!(", by {}", listed(cut.nets.iter().map(|net| known.net_name(*net)), 5)),
    };
    let layer = known.design.layer_name(cut.layer);
    format!("- {} on {layer} from {from} to {to}{by}", rounded(cut.length))
}

fn return_line(known: &Known, back: &Return) -> String {
    let worst = &back.detours[0];
    let net = known.net_name(back.net);
    let further = match worst.extra {
        Some(extra) => format!("{} further", rounded(extra)),
        None => "no way back".to_owned(),
    };
    let area = worst
        .area()
        .map_or(String::new(), |area| format!(", loop of {} mm²", trimmed(area, 1)));
    let others = match back.detours.len() {
        1 => String::new(),
        count => format!("; {count} places, {} in all", rounded(back.extra())),
    };
    format!("- {net}: {further} at {}{area}{others}", known.at(worst.at))
}

/// To a tenth of a millimetre, which is the size of the squares it was found with.
fn rounded(length: i64) -> String {
    mm((length + 50_000) / 100_000 * 100_000)
}
