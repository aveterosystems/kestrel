//! `simulate` for emissions: what the loops on the board radiate from 30 MHz to 1 GHz, against a limit, ranked.

use ecad_sim::{
    Control, Emitting,
    emissions::{Class, LOWEST, Standard, cable_allowed, loop_spectrum},
    loops::inductance,
};
use serde_json::Value;

use super::{Answer, Known, simulate::why};
use crate::{
    background::on_few_cores,
    simulate::{EmitterKind, Spoken, air_words, fast_nets, guess, hertz_text, margin_text, size_of, sources, spoken},
};

const ABOUT: &str = "Estimated radiated emissions, broadside, with the floor of the test site doubling the field. Each \
    loop radiates as a small loop, 1.316e-14 f² A I / r (Paul 2006), with the area its current encloses on the real \
    copper. The current is a trapezoid whose envelope bounds each harmonic. Margins are the limit less the field, \
    quasi-peak; below 0 is over. An estimate to rank sources, not checked against a measured board. A margin \
    says nothing of cables, which often radiate the most, and is only as good as a guessed \
    current. The near field is that loop's own, strongest where the place says, at the harmonic of its margin; nothing \
    radiates along the axis of its pattern, and the most square to it. Figures to give: standard (cispr32, fcc), class, metres (3, 10), cable_m; and \
    for one source: source, mhz, rise_ns, duty_percent, amps.";

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    let board = &known.design.board;
    let emitting = emitting_given(known.setup.emissions.clone(), given)?;
    let limit = emitting.limit();
    let fast = fast_nets(&known.design, &known.rails, &known.setup.signals);
    let nets: Vec<_> = fast.iter().map(|(net, _)| *net).collect();
    let control = Control {
        stop: Some(&known.stop),
        progress: None,
    };
    // The cables last, then what couldn't be judged, the worst margin first.
    let mut lines: Vec<((bool, bool, f64), String)> = vec![];
    for seen in sources(&known.design, &nets) {
        let speed = fast
            .iter()
            .find(|(net, _)| seen.kind == EmitterKind::Signal(*net))
            .map(|(_, s)| s);
        let (guessed, _) = guess((board, &known.setup, &known.rails), seen.kind, &seen.parts, speed);
        let wave = emitting.said(&seen.of).over(&guessed);
        let Some(asked) = seen.asked else {
            let allowed = cable_allowed(emitting.cable, LOWEST, &limit);
            let allowed = allowed.map_or("a quarter wavelength or longer".to_owned(), |a| {
                format!("the limit allows {:.2} µA at 30 MHz", a * 1e6)
            });
            lines.push((
                (true, true, 0.),
                format!("\n- {}: common mode not estimated; {allowed}.", seen.name),
            ));
            continue;
        };
        if let Some(problem) = wave.problem() {
            return Err(format!("{}: {problem}", seen.name));
        }
        let result = match on_few_cores(|| inductance(board, &known.setup, &asked, &control)) {
            Ok(result) => result,
            Err(failure) => {
                lines.push(((false, true, 0.), format!("\n- {}: {}", seen.name, why(failure))));
                continue;
            }
        };
        let spectrum = loop_spectrum(result.area, size_of(board, &seen.parts), &wave, &limit);
        let margin = spectrum.worst.map(|w| w.margin);
        let worst = spectrum.worst.map_or("nothing judged".to_owned(), |w| {
            format!("{} at {}", margin_text(w.margin), hertz_text(w.hertz))
        });
        let air =
            (spectrum.worst).and_then(|w| air_words(&result, &known.design.scene, w.hertz, wave.envelope(w.hertz)));
        let line = format!(
            "\n- {}: {}; area {:.3} mm² ± {:.0} %; {} {:.2} ns {:.0} % {:.3} A{}{}",
            seen.name,
            worst,
            result.area * 1e6,
            result.area_error * 100.,
            hertz_text(wave.hertz),
            wave.rise * 1e9,
            wave.duty * 100.,
            wave.amps,
            if emitting.said(&seen.of).is_guessed() {
                ", partly guessed"
            } else {
                ""
            },
            air.map_or(String::new(), |air| format!("; {air}"))
        );
        lines.push(((false, margin.is_none(), margin.unwrap_or(0.)), line));
    }
    lines.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut answer = Answer::new(ABOUT.to_owned());
    let judged = lines.first().filter(|((cable, unjudged, _), _)| !cable && !unjudged);
    answer.figure = judged.map_or(String::new(), |((.., margin), _)| margin_text(*margin));
    answer.text += &lines.into_iter().map(|(_, line)| line).collect::<String>();
    Ok(answer)
}

/// What is said for this once, on top of what the user set: the limit, and the current of one source.
fn emitting_given(mut emitting: Emitting, given: &Value) -> Result<Emitting, String> {
    let figures = &given["figures"];
    match figures["standard"].as_str() {
        None => {}
        Some("cispr32") => emitting.standard = Standard::Cispr32,
        Some("fcc") => emitting.standard = Standard::Fcc15,
        Some(other) => return Err(format!("standard {other} is cispr32 or fcc.")),
    }
    match figures["class"].as_str() {
        None => {}
        Some("A" | "a") => emitting.class = Class::A,
        Some("B" | "b") => emitting.class = Class::B,
        Some(other) => return Err(format!("class {other} is A or B.")),
    }
    match figures["metres"].as_f64() {
        None => {}
        Some(m) if m == 3. || m == 10. => emitting.metres = m,
        Some(m) => return Err(format!("metres {m} is 3 or 10.")),
    }
    match figures["cable_m"].as_f64() {
        None => {}
        Some(m) if (0.01..=100.).contains(&m) => emitting.cable = m,
        Some(m) => return Err(format!("cable_m {m} is out of range.")),
    }
    let Some(source) = figures["source"].as_str() else {
        return Ok(emitting);
    };
    // As its line names it, or as the setup keeps it.
    let source = source.trim_end_matches(" loop").trim_end_matches(" cable");
    let mut said = emitting.said(source);
    for (which, key, _) in Spoken::ALL {
        let Some(value) = figures.get(key).filter(|v| !v.is_null()) else {
            continue;
        };
        let Some(value) = value.as_f64() else {
            return Err(format!("{key} is a number."));
        };
        if !spoken(&mut said, which, Some(value)) {
            return Err(format!("{key} {value} is out of range."));
        }
    }
    emitting.say(said);
    Ok(emitting)
}
