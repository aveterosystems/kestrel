//! The five analyses, as the SPICE commands KiCad's simulator writes for them.
//!
//! Values are kept as typed, such as `1u` or `10Meg`, so that what the user wrote is what ngspice
//! reads and what is saved.

use crate::{number, to_spice};

/// One analysis and its settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Analysis {
    /// The operating point: every voltage and current with sources at their DC values.
    #[default]
    OperatingPoint,
    /// One source stepped from `start` to `stop`.
    DcSweep {
        source: String,
        start: String,
        stop: String,
        step: String,
    },
    /// Small signal against frequency, with `points` per decade or octave, or in all.
    Ac {
        scale: Scale,
        points: String,
        start: String,
        stop: String,
    },
    /// Against time, from 0 to `stop`, kept from `start`.
    Transient { step: String, stop: String, start: String },
    /// The noise at the net `output`, against `reference` if it isn't empty, and that noise
    /// referred to the input `source`, spread over frequency as AC is.
    Noise {
        output: String,
        reference: String,
        source: String,
        scale: Scale,
        points: String,
        start: String,
        stop: String,
    },
}

/// How AC points are spread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Decade,
    Octave,
    Linear,
}

impl Analysis {
    /// The five, with KiCad's starting settings.
    pub const NAMES: [&'static str; 5] = ["Operating point", "DC sweep", "AC", "Transient", "Noise"];

    /// What the user sees it called.
    pub fn name(&self) -> &'static str {
        Self::NAMES[self.index()]
    }

    /// Its place in [`Self::NAMES`].
    pub fn index(&self) -> usize {
        match self {
            Self::OperatingPoint => 0,
            Self::DcSweep { .. } => 1,
            Self::Ac { .. } => 2,
            Self::Transient { .. } => 3,
            Self::Noise { .. } => 4,
        }
    }

    /// The analysis at `index` in [`Self::NAMES`] with settings to start from.
    pub fn new(index: usize) -> Self {
        match index {
            1 => Self::DcSweep {
                source: "V1".into(),
                start: "0".into(),
                stop: "5".into(),
                step: "0.1".into(),
            },
            2 => Self::Ac {
                scale: Scale::Decade,
                points: "10".into(),
                start: "1".into(),
                stop: "1Meg".into(),
            },
            3 => Self::Transient {
                step: "1u".into(),
                stop: "1m".into(),
                start: "0".into(),
            },
            4 => Self::Noise {
                output: String::new(),
                reference: String::new(),
                source: "V1".into(),
                scale: Scale::Decade,
                points: "10".into(),
                start: "1".into(),
                stop: "1Meg".into(),
            },
            _ => Self::OperatingPoint,
        }
    }

    /// The SPICE command, such as `.tran 1u 1m`, or what is wrong with the settings.
    pub fn command(&self) -> Result<String, String> {
        match self {
            Self::OperatingPoint => Ok(".op".into()),
            Self::DcSweep {
                source,
                start,
                stop,
                step,
            } => {
                if source.trim().is_empty() || source.contains(char::is_whitespace) {
                    return Err("Name the source to sweep, such as V1.".into());
                }
                let (start, stop) = (value("Start", start)?, value("Stop", stop)?);
                let step = positive("Step", step)?;
                Ok(format!(".dc {source} {start} {stop} {step}"))
            }
            Self::Ac {
                scale,
                points,
                start,
                stop,
            } => Ok(format!(".ac {}", frequencies(*scale, points, start, stop)?)),
            Self::Transient { step, stop, start } => {
                let (step, end) = (positive("Time step", step)?, positive("Stop time", stop)?);
                let from = value("Start time", start)?;
                if number(start).is_some_and(|s| s < 0.0) || number(start) >= number(stop) {
                    return Err("Start time must be at least 0 and before the stop time.".into());
                }
                Ok(if number(start) == Some(0.0) {
                    format!(".tran {step} {end}")
                } else {
                    format!(".tran {step} {end} {from}")
                })
            }
            Self::Noise { .. } => self.noise_command(),
        }
    }

    /// The analysis a SPICE command asks for, such as one written on the sheet. Only its first line
    /// is read, as KiCad keeps options under it. `None` for others.
    pub fn read(command: &str) -> Option<Self> {
        let words: Vec<String> = command.lines().next()?.split_whitespace().map(str::to_owned).collect();
        let word = |at: usize| words.get(at).cloned();
        match words.first()?.to_lowercase().as_str() {
            ".op" => Some(Self::OperatingPoint),
            ".dc" => Some(Self::DcSweep {
                source: word(1)?,
                start: word(2)?,
                stop: word(3)?,
                step: word(4)?,
            }),
            ".ac" => Some(Self::Ac {
                scale: Scale::read(&word(1)?)?,
                points: word(2)?,
                start: word(3)?,
                stop: word(4)?,
            }),
            ".noise" => Self::read_noise(command.lines().next()?),
            ".tran" => Some(Self::Transient {
                step: word(1)?,
                stop: word(2)?,
                start: word(3).unwrap_or("0".into()),
            }),
            _ => None,
        }
    }
}

impl Scale {
    /// SPICE's word for it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Decade => "dec",
            Self::Octave => "oct",
            Self::Linear => "lin",
        }
    }

    /// The scale of SPICE's word for it: `dec`, `oct` or `lin`.
    pub fn read(word: &str) -> Option<Self> {
        match word.to_lowercase().as_str() {
            "dec" => Some(Self::Decade),
            "oct" => Some(Self::Octave),
            "lin" => Some(Self::Linear),
            _ => None,
        }
    }
}

/// How AC and noise spread their points, such as `dec 10 1 1Meg`, or what is wrong with it.
pub(super) fn frequencies(scale: Scale, points: &str, start: &str, stop: &str) -> Result<String, String> {
    let points = match points.trim().parse::<u32>() {
        Ok(points) if points > 0 => points,
        _ => return Err("Points must be a whole number above 0.".into()),
    };
    let (low, high) = (positive("Start frequency", start)?, positive("Stop frequency", stop)?);
    if number(stop) <= number(start) {
        return Err("Stop frequency must be above the start frequency.".into());
    }
    Ok(format!("{} {points} {low} {high}", scale.word()))
}

/// A number in SPICE notation, or what to tell the user.
pub(super) fn value(label: &str, text: &str) -> Result<String, String> {
    match number(text) {
        Some(_) => Ok(to_spice(text.trim())),
        None => Err(format!("{label} isn't a number: {text}")),
    }
}

pub(super) fn positive(label: &str, text: &str) -> Result<String, String> {
    let written = value(label, text)?;
    match number(text) {
        Some(found) if found > 0.0 => Ok(written),
        _ => Err(format!("{label} must be above 0.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_as_kicad_writes_them() {
        assert_eq!(Analysis::new(0).command().unwrap(), ".op");
        assert_eq!(Analysis::new(1).command().unwrap(), ".dc V1 0 5 0.1");
        assert_eq!(Analysis::new(2).command().unwrap(), ".ac dec 10 1 1Meg");
        assert_eq!(Analysis::new(3).command().unwrap(), ".tran 1u 1m");
        let late = Analysis::Transient {
            step: "1u".into(),
            stop: "2m".into(),
            start: "1m".into(),
        };
        assert_eq!(late.command().unwrap(), ".tran 1u 2m 1m");
    }

    #[test]
    fn bad_settings_are_refused() {
        let tran = |step: &str, stop: &str, start: &str| Analysis::Transient {
            step: step.into(),
            stop: stop.into(),
            start: start.into(),
        };
        assert_eq!(
            tran("1u", "-1m", "0").command(),
            Err("Stop time must be above 0.".into())
        );
        assert_eq!(tran("0", "1m", "0").command(), Err("Time step must be above 0.".into()));
        assert!(tran("1u", "1m", "2m").command().is_err());
        assert_eq!(
            tran("1u", "abc", "0").command(),
            Err("Stop time isn't a number: abc".into())
        );
        let ac = |points: &str, start: &str, stop: &str| Analysis::Ac {
            scale: Scale::Decade,
            points: points.into(),
            start: start.into(),
            stop: stop.into(),
        };
        assert_eq!(
            ac("0", "1", "1k").command(),
            Err("Points must be a whole number above 0.".into())
        );
        assert_eq!(
            ac("1.5", "1", "1k").command(),
            Err("Points must be a whole number above 0.".into())
        );
        assert!(ac("10", "1k", "1").command().is_err());
        assert!(ac("10", "0", "1k").command().is_err());
        let dc = Analysis::DcSweep {
            source: "".into(),
            start: "0".into(),
            stop: "1".into(),
            step: "0.1".into(),
        };
        assert!(dc.command().is_err());
    }

    #[test]
    fn sheet_commands_are_read() {
        for command in [
            ".op",
            ".dc V1 0 5 0.1",
            ".ac dec 10 1 1Meg",
            ".tran 1u 1m",
            ".tran 1u 2m 1m",
        ] {
            assert_eq!(Analysis::read(command).unwrap().command().unwrap(), command);
        }
        assert_eq!(Analysis::read(".pz 1 0 3 0 cur pol"), None);
    }
}
