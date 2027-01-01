//! The current in a source where the user says nothing: from what the design says, or else guessed, and which. The
//! window and the assistant both take it from here.

use ecad_model::Board;
use ecad_needs::Rail;
use ecad_sim::{
    Setup, converter_guess,
    emissions::Waveform,
    signal_guess,
    signals::{Edge, Speed, Told},
};

use super::Kind;
use crate::design::names::net_short;

/// What a figure is when nothing better is known.
const GUESS: &str = "a guess";

/// The current of a source, and where its frequency, rise time, duty cycle and current are from. `speed` is that of a
/// signal.
pub(crate) fn guess(
    (board, setup, rails): (&Board, &Setup, &[Rail]),
    kind: Kind,
    parts: &[usize],
    speed: Option<&Speed>,
) -> (Waveform, [String; 4]) {
    let guessed = || GUESS.to_owned();
    match kind {
        Kind::Converter | Kind::Cable => {
            let fed = parts.first().and_then(|switch| fed_by(board, setup, rails, *switch));
            let wave = converter_guess(fed.as_ref().map(|f| f.0));
            let amps = fed.map_or(guessed(), |(_, net)| format!("what the loads of {net} draw"));
            (wave, [guessed(), guessed(), "the cautious guess".to_owned(), amps])
        }
        Kind::Signal(net) => {
            let rise = speed.and_then(Speed::edge).unwrap_or(Edge::of_ordinary_logic());
            let name = board.nets.get(net.0 as usize).map_or("", |n| &n.name);
            let ohms = setup.signals.target(name).map(|t| t.ohms);
            let wave = signal_guess(rise.long_rise(), ohms);
            let edge_from = match speed.and_then(|s| s.told.as_ref()) {
                Some(Told::Set(_) | Told::SetOnClass(_)) => "its protocol",
                Some(_) => "what its names say",
                None => GUESS,
            };
            let amps = match ohms {
                Some(_) => "3.3 V into its target impedance, a guess",
                None => "3.3 V into 50 Ω, a guess",
            };
            let clock = "a clock with edges a tenth of its period, a guess".to_owned();
            (wave, [clock, edge_from.to_owned(), guessed(), amps.to_owned()])
        }
    }
}

/// The current a converter delivers, by the loads of the supply it feeds, with the supply's name.
fn fed_by(board: &Board, setup: &Setup, rails: &[Rail], switch: usize) -> Option<(f64, String)> {
    let rail = rails.iter().find(|r| r.source == Some(switch))?;
    let name = board.nets.get(rail.net.0 as usize)?.name.to_string();
    let volts = setup.supply_volts(&name).or(rail.volts);
    let (amps, _) = setup.step_of(&name, volts)?;
    Some((amps, net_short(&name)))
}
