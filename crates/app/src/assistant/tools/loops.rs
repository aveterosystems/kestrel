//! `simulate` for switching loops: the inductance of each, and what its capacitors do in it.

use ecad_sim::{
    Control,
    loops::{Loop, LoopResult, inductance},
};

use super::{Answer, Known, simulate::why, solved_picture};
use crate::{
    background::on_few_cores,
    simulate::{loop_name, loops_of, nanohenries, part_name},
};

const ABOUT: &str = "Inductance of the loop that each converter switches its current in, on the copper as it is. The \
    smaller, the less ringing and radiation. No standard sets a limit, so compare it with another layout of this board:";
const LEFT_OUT: &str = "Parts count as flat metal 0.2 mm above their pads. What is inside them comes on top, and is the \
    same for every layout with the same parts.";

pub(super) fn answer(known: &Known) -> Result<Answer, String> {
    let board = &known.design.board;
    let all = loops_of(board, &known.design.schematic);
    if all.is_empty() {
        return Err(
            "There is no switching converter with a capacitor at its switches here. If there is one, \
            read_layout_needs has no loop for it yet."
                .to_owned(),
        );
    }
    let control = Control {
        stop: Some(&known.stop),
        progress: None,
    };
    let solve = |asked: &Loop| on_few_cores(|| inductance(board, &known.setup, asked, &control));
    let mut answer = Answer::new(ABOUT.to_owned());
    let mut largest: Option<(&Loop, LoopResult)> = None;
    for asked in &all {
        let found = match solve(asked) {
            Ok(found) => found,
            // The other loops still have their figures.
            Err(failure) => {
                answer.text += &format!("\n- {}: {}", loop_name(board, asked), why(failure));
                continue;
            }
        };
        answer.text += &line(known, asked, &found);
        if largest.as_ref().is_none_or(|(_, most)| found.henries > most.henries) {
            largest = Some((asked, found));
        }
    }
    answer.text += &format!("\n{LEFT_OUT}");
    if let Some((asked, found)) = largest {
        solved_picture::add_loop(known, asked, &found, &mut answer)?;
        answer.figure = nanohenries(found.henries);
    }
    Ok(answer)
}

fn line(known: &Known, asked: &Loop, found: &LoopResult) -> String {
    let board = &known.design.board;
    let capacitors = asked.capacitors.iter().zip(&found.capacitors).map(|(passed, result)| {
        let name = part_name(board, passed);
        match result.alone {
            Some(alone) => format!(
                "{name} with {:.0} % of the current, {} if alone",
                result.share * 100.,
                nanohenries(alone)
            ),
            None => format!("{name}, which isn't joined to the switches"),
        }
    });
    format!(
        "\n- {}: {}, copper right to about {:.0} %. Through {}.",
        loop_name(board, asked),
        nanohenries(found.henries),
        found.error * 100.,
        capacitors.collect::<Vec<_>>().join(", and ")
    )
}
