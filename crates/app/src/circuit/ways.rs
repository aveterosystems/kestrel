//! How the analysis is run: once, as a sweep of one part, as Monte Carlo over the parts'
//! tolerances, or at the corners of worst case. The settings of each stay while another is chosen.
//! What each means is worked out in `ecad_spice::runs`.

use ecad_spice::runs::{Distribution, Mode, Plan, RUNS, Spacing, Sweep, monte_carlo_runs};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::tuning::Tuner;
use crate::{
    editing::typed::new_box,
    widgets::{Seg, choice, refusal, rows::named, seg},
    workspace::Workspace,
};

/// One way of running.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Way {
    #[default]
    Once,
    Sweep,
    MonteCarlo,
    WorstCase,
}

/// The ways, in the order they are shown.
pub(crate) const WAYS: [(Way, &str); 4] = [
    (Way::Once, "Once"),
    (Way::Sweep, "Sweep"),
    (Way::MonteCarlo, "Monte Carlo"),
    (Way::WorstCase, "Worst case"),
];

const SPACINGS: [(Spacing, &str); 3] = [
    (Spacing::List, "List"),
    (Spacing::Linear, "Linear"),
    (Spacing::Logarithmic, "Log"),
];

const DISTRIBUTIONS: [(Distribution, &str); 2] =
    [(Distribution::Uniform, "Uniform"), (Distribution::Gaussian, "Gaussian")];

/// The way chosen and the settings of every way.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ways {
    pub chosen: Way,
    pub sweep: Sweep,
    pub runs: String,
    pub distribution: Distribution,
    pub seed: u64,
    /// The parts tuned by hand, which every way runs with.
    pub tuners: Vec<Tuner>,
}

/// A box of a way's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Entry {
    Part,
    List,
    From,
    To,
    Steps,
    Runs,
    Seed,
    /// The part to tune next.
    Tune,
}

impl Default for Ways {
    fn default() -> Self {
        Self {
            chosen: Way::Once,
            sweep: Sweep {
                steps: "5".into(),
                ..Sweep::default()
            },
            runs: RUNS.into(),
            distribution: Distribution::Uniform,
            seed: 1,
            tuners: vec![],
        }
    }
}

impl Ways {
    /// The simulation as asked for, of the analysis given.
    pub(crate) fn plan(&self, analysis: &ecad_spice::Analysis) -> Plan {
        let mode = match self.chosen {
            Way::Once => Mode::Once,
            Way::Sweep => Mode::Sweep(self.sweep.clone()),
            Way::MonteCarlo => Mode::MonteCarlo {
                runs: self.runs.clone(),
                distribution: self.distribution,
                seed: self.seed,
            },
            Way::WorstCase => Mode::WorstCase,
        };
        let tuned = self.tuners.iter().map(|t| (t.reference.clone(), t.value)).collect();
        Plan {
            analysis: analysis.clone(),
            mode,
            tuned,
        }
    }

    /// What is wrong with the settings of the way chosen, as far as can be told without the circuit.
    pub(crate) fn refused(&self) -> Option<String> {
        match self.chosen {
            Way::Sweep => self.sweep.values().err(),
            Way::MonteCarlo => monte_carlo_runs(&self.runs).err(),
            _ => None,
        }
    }

    fn typed(&self, which: Entry) -> String {
        match which {
            Entry::Part => self.sweep.part.clone(),
            Entry::List => self.sweep.list.clone(),
            Entry::From => self.sweep.from.clone(),
            Entry::To => self.sweep.to.clone(),
            Entry::Steps => self.sweep.steps.clone(),
            Entry::Runs => self.runs.clone(),
            Entry::Seed => self.seed.to_string(),
            Entry::Tune => String::new(),
        }
    }

    /// Puts in what was typed, or says why it can't stand. Whether a sweep's values fit together
    /// is for [`Self::refused`] to say.
    pub(crate) fn set(&mut self, which: Entry, typed: &str) -> Result<(), String> {
        let typed = typed.trim().to_owned();
        let number = |label: &str| match ecad_spice::number(&typed) {
            Some(_) => Ok(typed.clone()),
            None => Err(format!("{label} isn't a number: {typed}")),
        };
        match which {
            Entry::Part if typed.is_empty() || typed.contains(char::is_whitespace) => {
                return Err("Name the part to sweep, such as R1.".into());
            }
            Entry::Part => self.sweep.part = typed,
            Entry::List => self.sweep.list = typed,
            Entry::From => self.sweep.from = number("From")?,
            Entry::To => self.sweep.to = number("To")?,
            Entry::Steps => self.sweep.steps = typed,
            Entry::Runs => {
                monte_carlo_runs(&typed)?;
                self.runs = typed;
            }
            Entry::Seed => {
                self.seed = typed
                    .parse()
                    .map_err(|_| "Seed must be a whole number from 0.".to_owned())?
            }
            Entry::Tune => {}
        }
        Ok(())
    }
}

impl Workspace {
    /// The choice of way, and the settings of the one chosen.
    pub(super) fn way_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ways = self.circuit.ways.clone();
        let on = WAYS.iter().position(|w| w.0 == ways.chosen);
        let names = WAYS.iter().map(|w| choice(w.1)).collect();
        let pick = seg(
            "circuit ways",
            Seg::Wide,
            names,
            on,
            &self.theme,
            cx,
            |this, i, _, cx| {
                this.circuit.ways.chosen = WAYS[i].0;
                cx.notify();
            },
        );
        // The whole width, as the analyses above it, so all four ways fit at the panel's usual width.
        let mut rows = vec![div().pt(px(6.)).pb(px(4.)).child(pick).into_any_element()];
        match ways.chosen {
            Way::Sweep => {
                rows.push(self.way_row(Entry::Part, "Part", window, cx));
                let on = SPACINGS.iter().position(|s| s.0 == ways.sweep.spacing);
                let names = SPACINGS.iter().map(|s| choice(s.1)).collect();
                let pick = seg(
                    "sweep spacing",
                    Seg::Wide,
                    names,
                    on,
                    &self.theme,
                    cx,
                    |this, i, _, cx| {
                        this.circuit.ways.sweep.spacing = SPACINGS[i].0;
                        cx.notify();
                    },
                );
                rows.push(named(&self.theme, "Steps", div().child(pick)).into_any_element());
                let boxes = match ways.sweep.spacing {
                    Spacing::List => vec![(Entry::List, "Values")],
                    _ => vec![(Entry::From, "From"), (Entry::To, "To"), (Entry::Steps, "Count")],
                };
                for (which, name) in boxes {
                    rows.push(self.way_row(which, name, window, cx));
                }
            }
            Way::MonteCarlo => {
                rows.push(self.way_row(Entry::Runs, "Runs", window, cx));
                let on = DISTRIBUTIONS.iter().position(|d| d.0 == ways.distribution);
                let names = DISTRIBUTIONS.iter().map(|d| choice(d.1)).collect();
                let pick = seg(
                    "distribution",
                    Seg::Wide,
                    names,
                    on,
                    &self.theme,
                    cx,
                    |this, i, _, cx| {
                        this.circuit.ways.distribution = DISTRIBUTIONS[i].0;
                        cx.notify();
                    },
                );
                rows.push(named(&self.theme, "Spread", div().child(pick)).into_any_element());
                rows.push(self.way_row(Entry::Seed, "Seed", window, cx));
            }
            Way::Once | Way::WorstCase => {}
        }
        rows
    }

    pub(super) fn way_row(
        &mut self,
        which: Entry,
        name: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
            this.way_entered(which, leaving, window, cx)
        };
        let make = move |window: &mut Window, cx: &mut Context<Self>| new_box(name.into(), entered, window, cx);
        let theme = self.theme.clone();
        let shown = self.circuit.ways.typed(which);
        let boxes = &mut self.circuit.way_boxes;
        let hint = match which {
            Entry::Part | Entry::Tune => "R1, C2 or V1",
            Entry::List => "1k 2k2 4k7",
            Entry::From => "500",
            Entry::To => "2k",
            _ => "",
        };
        let body = boxes.show_in_row(&which, (shown, (hint, ""), ()), make, &theme, window, cx);
        let body = div()
            .relative()
            .debug_selector(move || format!("circuit {name}"))
            .child(body)
            .children(refusal(boxes.wrong(&which), &theme));
        named(&theme, name, body).into_any_element()
    }

    fn way_entered(&mut self, which: Entry, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, ())) = self.circuit.way_boxes.typed(&which, cx) else {
            return;
        };
        if which == Entry::Tune {
            return self.add_tuner(&words, window, cx);
        }
        if words == shown {
            return self.circuit.way_boxes.fill(&which, shown, (), window, cx);
        }
        match self.circuit.ways.set(which, &words) {
            Ok(()) => self.circuit.way_boxes.fill(&which, words, (), window, cx),
            Err(why) if leaving => {
                self.flash(format!("{why} It wasn't changed."), cx);
                self.circuit.way_boxes.fill(&which, shown, (), window, cx);
            }
            Err(why) => self.circuit.way_boxes.refuse(&which, why),
        }
        cx.notify();
    }
}
