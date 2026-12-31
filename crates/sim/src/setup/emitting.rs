//! What emissions are judged against, and what the user says of the current in each source.

use serde::{Deserialize, Serialize};

use crate::emissions::{Class, Limit, Standard, Waveform};

/// How often a converter switches until the user says. A guess: at 2.2 MHz the field is 13 dB higher.
pub const USUAL_SWITCHING: f64 = 500e3;
/// How fast the switches of a converter turn over, from 10 to 90 %, until the user says. A guess: at 1 ns
/// the field is up to 14 dB higher.
pub const USUAL_SWITCH_RISE: f64 = 5e-9;
/// The current a converter switches until the user says or the loads of its output give one.
pub const USUAL_SWITCH_AMPS: f64 = 1.0;
/// What a signal swings by and the line it drives, until the user says.
pub const USUAL_SWING: f64 = 3.3;
pub const USUAL_LINE: f64 = 50.0;
/// How long a cable is until the user says, in metres.
pub const USUAL_CABLE: f64 = 1.0;

/// The limit and the current of each source.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Emitting {
    pub standard: Standard,
    pub class: Class,
    /// 3 or 10.
    pub metres: f64,
    /// Of every cable, in metres.
    pub cable: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Switched>,
}

impl Default for Emitting {
    fn default() -> Self {
        Self {
            standard: Standard::default(),
            class: Class::default(),
            metres: 3.0,
            cable: USUAL_CABLE,
            sources: vec![],
        }
    }
}

/// What the user says of the current in one source. What is missing is guessed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Switched {
    /// The source: the parts that switch a loop, such as "U1", or a net.
    pub of: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hertz: Option<f64>,
    /// From 10 to 90 %, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rise: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duty: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amps: Option<f64>,
}

impl Emitting {
    pub(crate) fn is_usual(&self) -> bool {
        *self == Self::default()
    }

    /// The limit line the sources are judged against.
    pub fn limit(&self) -> Limit {
        Limit {
            standard: self.standard,
            class: self.class,
            metres: self.metres,
        }
    }

    /// What the user said of a source, if anything.
    pub fn said(&self, of: &str) -> Switched {
        let found = self.sources.iter().find(|s| s.of == of).cloned();
        found.unwrap_or(Switched {
            of: of.to_owned(),
            ..Switched::default()
        })
    }

    /// Keeps what the user said of a source, and forgets it once nothing is left.
    pub fn say(&mut self, said: Switched) {
        self.sources.retain(|s| s.of != said.of);
        if said
            != (Switched {
                of: said.of.clone(),
                ..Switched::default()
            })
        {
            self.sources.push(said);
        }
    }
}

impl Switched {
    /// Whether any of it is left to a guess.
    pub fn is_guessed(&self) -> bool {
        [self.hertz, self.rise, self.duty, self.amps].contains(&None)
    }

    /// The waveform with what was said, and `guess` for the rest.
    pub fn over(&self, guess: &Waveform) -> Waveform {
        Waveform {
            hertz: self.hertz.unwrap_or(guess.hertz),
            rise: self.rise.unwrap_or(guess.rise),
            duty: self.duty.unwrap_or(guess.duty),
            amps: self.amps.unwrap_or(guess.amps),
        }
    }
}

/// The guess for a converter that switches `amps`: half the time on gives the highest harmonics, so it is the cautious
/// one.
pub fn converter_guess(amps: Option<f64>) -> Waveform {
    Waveform {
        hertz: USUAL_SWITCHING,
        rise: USUAL_SWITCH_RISE,
        duty: 0.5,
        amps: amps.unwrap_or(USUAL_SWITCH_AMPS),
    }
}

/// The guess for a signal with edges of `rise`: a clock whose edges each take a tenth of its period, swinging by
/// [`USUAL_SWING`] into a line of `ohms`.
pub fn signal_guess(rise: f64, ohms: Option<f64>) -> Waveform {
    Waveform {
        hertz: (0.1 / rise).min(crate::emissions::HIGHEST),
        rise,
        duty: 0.5,
        amps: USUAL_SWING / ohms.unwrap_or(USUAL_LINE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Setup;

    #[test]
    fn what_is_said_is_saved_and_what_is_not_is_guessed() {
        let mut setup = Setup::default();
        assert!(!setup.to_json().contains("emissions"));
        let mut said = setup.emissions.said("U1");
        said.hertz = Some(2.2e6);
        setup.emissions.say(said.clone());
        setup.emissions.class = Class::A;
        assert_eq!(Setup::from_json(&setup.to_json()).unwrap(), setup);
        let wave = setup.emissions.said("U1").over(&converter_guess(Some(3.0)));
        assert_eq!((wave.hertz, wave.amps, wave.duty), (2.2e6, 3.0, 0.5));
        assert!(said.is_guessed());
        said.hertz = None;
        setup.emissions.say(said);
        assert!(setup.emissions.sources.is_empty());
        // The guesses can be real.
        assert_eq!(converter_guess(None).problem(), None);
        assert_eq!(signal_guess(1e-9, None).problem(), None);
        assert_eq!(signal_guess(50e-12, Some(90.0)).problem(), None);
    }
}
