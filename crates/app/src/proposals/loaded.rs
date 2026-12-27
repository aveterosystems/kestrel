//! What the board of a proposal loses in voltage and how warm it gets, with the loads it was given. The board as it is
//! gets the same loads, so that only the layout makes the difference.

use std::sync::{Arc, atomic::AtomicBool};

use ecad_actions::loads::{assumed, gaps, loads_of};
use ecad_sim::Setup;
use gpui::{Div, ParentElement, Styled, div, px};

use super::State;
use crate::{
    design::{Design, names::net_short},
    simulate::{Hottest, Loss, MOST_LOST, Worst, give_or_take, over_heat, worst},
    widgets::Compared,
    workspace::Workspace,
};

/// How many assumed loads are named.
const NAMED: usize = 4;

/// What the card says of it.
pub(super) struct Loaded {
    /// The loads that nobody has said.
    assumed: Vec<String>,
    /// What the loads leave out, without which the figures look better than they are.
    gaps: Vec<String>,
    /// What the board may reach, in °C.
    limit: f64,
    figures: Figures,
}

enum Figures {
    /// The board has no loads.
    Unset,
    Working,
    /// The board as it is, and with the changes.
    Known(Box<[Worst; 2]>),
    Failed,
}

/// Both boards with their setups, before they are solved.
pub(super) struct Loading {
    now: (Design, Setup),
    after: (Design, Setup),
    assumed: Vec<String>,
    gaps: Vec<String>,
    limit: f64,
    pub(super) stop: Arc<AtomicBool>,
}

impl Loading {
    /// `None` when nothing is set to work with.
    pub(super) fn new(now: &State, after: &State, limit: f64) -> Option<Self> {
        let loads = after.setup.loads();
        // One half of a circuit says nothing.
        if loads.parts.is_empty() && (loads.sources.is_empty() || loads.loads.is_empty()) {
            return None;
        }
        let mut same = now.setup.clone();
        same.set_loads(loads);
        let design = after.checks.design();
        Some(Self {
            assumed: assumed(&loads_of(&design.board)),
            gaps: gaps(&design.board, &design.schematic, &after.setup),
            now: (now.checks.design().clone(), same),
            after: (design.clone(), after.setup.clone()),
            limit,
            stop: Arc::default(),
        })
    }

    pub(super) fn run(self) -> [Worst; 2] {
        let after = worst(&self.after.0, &self.after.1, None, &self.stop);
        let (design, setup) = &self.now;
        let mut now = match design.has_board {
            true => {
                let net = after.drop.as_ref().map(|drop| drop.net.as_str());
                worst(design, setup, net, &self.stop)
            }
            false => Worst::default(),
        };
        // A net alone says nothing beside another one.
        now.drop = now.drop.filter(|_| after.drop.is_some());
        [now, after]
    }
}

impl Loaded {
    pub(super) fn new(loading: Option<&Loading>) -> Self {
        Self {
            assumed: loading.map_or(vec![], |loading| loading.assumed.clone()),
            gaps: loading.map_or(vec![], |loading| loading.gaps.clone()),
            limit: loading.map_or(0., |loading| loading.limit),
            figures: loading.map_or(Figures::Unset, |_| Figures::Working),
        }
    }

    pub(super) fn came(&mut self, found: Option<[Worst; 2]>) {
        self.figures = found.map_or(Figures::Failed, |found| Figures::Known(found.into()));
    }

    /// What is over its limit.
    fn faults(&self) -> Vec<String> {
        let Figures::Known(found) = &self.figures else {
            return vec![];
        };
        let [_, after] = &**found;
        let drop = after.drop.as_ref().filter(|drop| drop.is_over()).map(|drop| {
            let (part, net, most) = (&drop.part, net_short(&drop.net), MOST_LOST * 100.);
            format!("{part} on {net} loses more than {most} % of its voltage.")
        });
        let place = after.hottest.as_ref().filter(|place| place.celsius > self.limit);
        drop.into_iter()
            .chain(place.and_then(|place| self.heat(place)))
            .collect()
    }

    /// How a place stands to the limit, unless it surely keeps to it.
    fn heat(&self, place: &Hottest) -> Option<String> {
        let over = over_heat(place.celsius, place.within, self.limit)?;
        let range = give_or_take(place.celsius, place.within);
        let (near, limit) = (&place.near, self.limit);
        Some(format!("{range} °C near {near}, {over} the limit of {limit} °C."))
    }

    /// What the figures rest on, and which are missing.
    fn notes(&self) -> Vec<String> {
        let mut out = vec![];
        match &self.figures {
            Figures::Unset => out.push("Voltage drop and heat not checked. No loads are set.".to_owned()),
            Figures::Working => out.push("Simulating voltage drop and heat…".to_owned()),
            Figures::Failed => out.push("Voltage drop and heat not checked (internal error).".to_owned()),
            Figures::Known(found) => {
                let [_, after] = &**found;
                let place = after.hottest.as_ref().filter(|place| place.celsius <= self.limit);
                out.extend(place.and_then(|place| self.heat(place)));
                let problem = after.problem.as_deref();
                match (&after.drop, &after.hottest) {
                    (None, None) => out.push(format!(
                        "Voltage drop and heat not checked. {}",
                        problem.unwrap_or_default()
                    )),
                    (None, Some(_)) => out.push(format!(
                        "Voltage drop not checked. {}",
                        problem.unwrap_or("Nothing takes current.")
                    )),
                    (Some(_), None) => out.push("Heat not checked. No part has its watts set.".to_owned()),
                    _ => {}
                }
            }
        }
        out.extend(self.gaps.iter().cloned());
        out.extend((!self.assumed.is_empty()).then(|| {
            let named = self.assumed.iter().take(NAMED).cloned().collect::<Vec<_>>().join(", ");
            match self.assumed.len().saturating_sub(NAMED) {
                0 => format!("Assumed loads: {named}"),
                more => format!("Assumed loads: {named} and {more} more"),
            }
        }));
        out
    }

    /// Beside the board as it is.
    fn rows(&self) -> Vec<Compared> {
        let Figures::Known(found) = &self.figures else {
            return vec![];
        };
        let [now, after] = &**found;
        let share = |worst: &Worst| worst.drop.as_ref().map(|drop| drop.share() * 100.);
        let celsius = |worst: &Worst| worst.hottest.as_ref().map(|place| place.celsius);
        let drop = after.drop.as_ref().map(|Loss { net, .. }| Compared {
            name: format!("Drop on {}, %", net_short(net)).into(),
            before: share(now),
            after: share(after),
            digits: 1,
            is_fault: true,
            limit: Some(MOST_LOST * 100.),
        });
        let heat = after.hottest.as_ref().map(|_| Compared {
            name: "Hottest place, °C".into(),
            before: celsius(now),
            after: celsius(after),
            digits: 0,
            is_fault: true,
            limit: Some(self.limit),
        });
        drop.into_iter().chain(heat).collect()
    }
}

impl Workspace {
    /// Two more rows for the table of the card.
    pub(super) fn loaded_rows(&self) -> Vec<Compared> {
        let open = self.proposals.open.as_ref();
        open.and_then(|open| open.loaded.as_ref()).map_or(vec![], Loaded::rows)
    }

    /// All of it in words.
    #[cfg(test)]
    pub(crate) fn loaded_in_words(&self) -> Vec<String> {
        let loaded = self.proposals.open.as_ref().and_then(|open| open.loaded.as_ref());
        let rows = |loaded: &Loaded| {
            let rows = loaded.rows().into_iter();
            let rows = rows.map(|row| format!("{}: {:?} -> {:?}", row.name, row.before, row.after));
            rows.chain(loaded.faults()).chain(loaded.notes()).collect()
        };
        loaded.map_or(vec![], rows)
    }

    /// What is to be said of them, under that table.
    pub(super) fn loaded_notes(&self) -> Option<Div> {
        let loaded = self.proposals.open.as_ref()?.loaded.as_ref()?;
        let theme = &self.theme;
        let note = |colour| move |words: String| div().text_color(colour).child(words);
        let out = div().flex().flex_col().gap(px(4.)).text_size(px(12.));
        let out = out.children(loaded.faults().into_iter().map(note(theme.err)));
        Some(out.children(loaded.notes().into_iter().map(note(theme.ink3))))
    }
}

#[cfg(test)]
mod tests {
    use ecad_sim::{Basis, Demand};
    use gpui::TestAppContext;

    use super::*;
    use crate::{checks::Before, example, workspace::tests::open};

    fn state(before: &Before, design: Design) -> State {
        State {
            setup: design.setup.clone(),
            checks: before.of_design(design.into()),
            found: [None, None],
        }
    }

    #[gpui::test]
    fn both_boards_are_measured_with_the_same_loads(cx: &mut TestAppContext) {
        let design = example::design();
        let (view, cx) = open(design.clone(), cx);
        let before = view.read_with(cx, |this, _| this.before());
        // Each part takes twenty times as much, and one of them is a guess.
        let mut heavy = design.clone();
        let mut setup = design.setup.clone();
        for load in &mut setup.loads {
            let Demand::Amps(amps) = &mut load.draws else { panic!() };
            *amps *= 20.;
        }
        setup.loads[0].basis = Basis::Assumed("a guess".into());
        // Heat takes long, and has a test of its own.
        setup.parts.clear();
        heavy.set_up(setup);
        let now = state(&before, design.clone());
        let loading = Loading::new(&now, &state(&before, heavy), 85.).unwrap();
        let mut loaded = Loaded::new(Some(&loading));
        assert_eq!(loaded.notes()[0], "Simulating voltage drop and heat…");
        assert!(loaded.rows().is_empty());
        loaded.came(Some(loading.run()));
        let rows = loaded.rows();
        let row = rows.iter().find(|row| row.name.starts_with("Drop on ")).unwrap();
        assert!(row.after > Some(3.), "{:?}", row.after);
        assert_eq!(row.before, row.after, "nothing but the loads is other");
        let faults = loaded.faults();
        assert!(faults[0].ends_with("loses more than 3 % of its voltage."), "{faults:?}");
        let load = &heavy_name(&design);
        assert!(
            loaded.notes().contains(&format!("Assumed loads: {load}")),
            "{:?}",
            loaded.notes()
        );

        // Without loads that's what it says, and one half of them is none.
        let mut half = design.clone();
        half.setup.loads.clear();
        half.setup.parts.clear();
        assert!(Loading::new(&now, &state(&before, half), 85.).is_none());
        assert_eq!(
            Loaded::new(None).notes(),
            ["Voltage drop and heat not checked. No loads are set."]
        );
    }

    /// What the first load of a design is called.
    fn heavy_name(design: &Design) -> String {
        let pins = &design.setup.loads[0].from;
        format!("{} on {}", pins.part, net_short(&pins.net))
    }

    #[test]
    fn a_hot_place_is_held_against_the_limit_with_its_doubt() {
        let hot = |celsius: f64| {
            let place = Hottest {
                celsius,
                within: 10.,
                near: "U1".into(),
            };
            let after = Worst {
                hottest: Some(place),
                ..Worst::default()
            };
            Loaded {
                assumed: vec![],
                gaps: vec![],
                limit: 85.,
                figures: Figures::Known([Worst::default(), after].into()),
            }
        };
        assert!(hot(70.).faults().is_empty());
        assert!(hot(80.).faults().is_empty());
        assert_eq!(
            hot(80.).notes()[0],
            "80 ± 10 °C near U1, maybe over the limit of 85 °C."
        );
        assert_eq!(
            hot(90.).faults(),
            ["90 ± 10 °C near U1, probably over the limit of 85 °C."]
        );
        assert_eq!(hot(99.).faults(), ["99 ± 10 °C near U1, over the limit of 85 °C."]);
        assert_eq!(hot(70.).notes(), ["Voltage drop not checked. Nothing takes current."]);
    }
}
