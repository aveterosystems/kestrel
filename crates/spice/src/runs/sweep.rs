//! A sweep: one part stepped through values, the analysis run once at each. The values are listed,
//! or spread evenly from one to another, in a line or by ratio. KiCad's tuners step in a line
//! with 2 to 100 steps (eeschema/widgets/tuner_slider.cpp); a list and steps by ratio are added
//! here, as values such as resistances are often stepped by decade.

use crate::number;

/// How the values of a sweep are given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spacing {
    /// Each value written in a list.
    List,
    /// From one to another in equal steps.
    #[default]
    Linear,
    /// From one to another in equal ratios.
    Logarithmic,
}

/// One part and the values it takes, as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sweep {
    /// Its reference, such as `R1`.
    pub part: String,
    pub spacing: Spacing,
    /// The values of a list, such as `1k 2k2 4k7`, apart by spaces or commas.
    pub list: String,
    pub from: String,
    pub to: String,
    /// How many values from `from` to `to`, both ends counted.
    pub steps: String,
}

/// The fewest and most values of a sweep, as KiCad's tuners allow.
const STEPS: std::ops::RangeInclusive<usize> = 2..=100;

impl Sweep {
    /// The values it steps through, or what is wrong with it.
    pub fn values(&self) -> Result<Vec<f64>, String> {
        if self.part.trim().is_empty() {
            return Err("Name the part to sweep, such as R1.".into());
        }
        if self.spacing == Spacing::List {
            return list(&self.list);
        }
        let read = |label: &str, text: &str| number(text).ok_or_else(|| format!("{label} isn't a number: {text}"));
        let (from, to) = (read("From", &self.from)?, read("To", &self.to)?);
        let steps = match self.steps.trim().parse::<usize>() {
            Ok(steps) if STEPS.contains(&steps) => steps,
            _ => {
                return Err(format!(
                    "Steps must be a whole number from {} to {}.",
                    STEPS.start(),
                    STEPS.end()
                ));
            }
        };
        if from == to {
            return Err("From and To must differ.".into());
        }
        let share = |at: usize| at as f64 / (steps - 1) as f64;
        Ok(match self.spacing {
            Spacing::Logarithmic if from <= 0.0 || to <= 0.0 => {
                return Err("Steps by ratio need From and To above 0.".into());
            }
            Spacing::Logarithmic => (0..steps).map(|at| from * (to / from).powf(share(at))).collect(),
            _ => (0..steps).map(|at| from + (to - from) * share(at)).collect(),
        })
    }
}

fn list(text: &str) -> Result<Vec<f64>, String> {
    let words: Vec<&str> = text.split([' ', ',', ';', '\t']).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return Err("List the values, such as 1k 2k2 4k7.".into());
    }
    if words.len() > *STEPS.end() {
        return Err(format!("A list has at most {} values.", STEPS.end()));
    }
    let values = words
        .iter()
        .map(|word| number(word).ok_or_else(|| format!("{word} isn't a number.")));
    values.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sweep(spacing: Spacing, from: &str, to: &str, steps: &str) -> Sweep {
        Sweep {
            part: "R1".into(),
            spacing,
            from: from.into(),
            to: to.into(),
            steps: steps.into(),
            list: String::new(),
        }
    }

    #[test]
    fn steps_are_even_in_a_line_or_by_ratio() {
        assert_eq!(
            sweep(Spacing::Linear, "1k", "2k", "3").values(),
            Ok(vec![1e3, 1.5e3, 2e3])
        );
        let decades = sweep(Spacing::Logarithmic, "10", "10k", "4").values().unwrap();
        for (found, exact) in decades.iter().zip([10.0, 100.0, 1e3, 1e4]) {
            assert!((found / exact - 1.0).abs() < 1e-12, "{decades:?}");
        }
        let down = sweep(Spacing::Linear, "5", "-5", "2").values();
        assert_eq!(down, Ok(vec![5.0, -5.0]));
    }

    #[test]
    fn lists_are_read_as_typed() {
        let listed = Sweep {
            part: "C1".into(),
            spacing: Spacing::List,
            list: "1n, 2.2n 4.7nF".into(),
            ..Sweep::default()
        };
        assert_eq!(listed.values(), Ok(vec![1e-9, 2.2e-9, 4.7e-9]));
        let wrong = Sweep {
            list: "1n abc".into(),
            ..listed.clone()
        };
        assert_eq!(wrong.values(), Err("abc isn't a number.".into()));
        let empty = Sweep {
            list: " ".into(),
            ..listed
        };
        assert!(empty.values().is_err());
    }

    #[test]
    fn sweeps_that_cant_be_made_are_refused() {
        assert!(
            sweep(Spacing::Linear, "1", "2", "1")
                .values()
                .unwrap_err()
                .contains("2 to 100")
        );
        assert!(sweep(Spacing::Linear, "1", "2", "101").values().is_err());
        assert!(sweep(Spacing::Linear, "1", "1", "5").values().is_err());
        assert!(
            sweep(Spacing::Logarithmic, "0", "1k", "5")
                .values()
                .unwrap_err()
                .contains("above 0")
        );
        assert!(
            sweep(Spacing::Linear, "one", "2", "5")
                .values()
                .unwrap_err()
                .contains("From")
        );
        let unnamed = Sweep {
            part: String::new(),
            ..sweep(Spacing::Linear, "1", "2", "5")
        };
        assert!(unnamed.values().unwrap_err().contains("Name the part"));
    }
}
