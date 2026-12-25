//! The widths that give each impedance on every layer, from the field solver.

use std::sync::Arc;

use ecad_model::{Board, LayerId, LayerKind, Nm, StackLayer};
use ecad_sim::{
    Problem, Profile,
    impedance::{Arrangement, Limits, Line, Stackup},
};
use gpui::{AppContext, Context, Task};

use crate::{
    design::Design,
    simulate::{fitting, limits, planes},
    widgets::ms,
    workspace::Workspace,
};

/// The widths that were asked for, and those that are known.
#[derive(Default)]
pub(super) struct Widths {
    asked: Option<Question>,
    pub known: Option<Known>,
    working: Option<Task<()>>,
}

impl Widths {
    /// What is known was asked for before something changed.
    pub(super) fn are_old(&self) -> bool {
        self.working.is_some()
    }
}

/// All that the widths depend on.
#[derive(Clone, Debug, PartialEq)]
struct Question {
    stack: Arc<Vec<StackLayer>>,
    /// Every layer that can hold tracks, with the planes they go by.
    layers: Vec<(LayerId, Vec<LayerId>)>,
    profiles: Vec<Profile>,
    limits: Limits,
}

/// For each layer, what every profile takes there. Or what is missing from the stack before anything can be known.
pub(super) type Known = Result<Vec<(LayerId, Vec<Fit>)>, String>;

/// A width, with the gap of a pair, or why there is none.
pub(super) type Fit = Result<(Nm, Option<Nm>), String>;

impl Workspace {
    /// Works the widths out again if anything they depend on has changed.
    pub(super) fn ask_for_widths(&mut self, cx: &mut Context<Self>) {
        let question = question(&self.design, &self.simulation.setup.signals.profiles);
        let widths = &mut self.stack_page.widths;
        if widths.asked.as_ref() == Some(&question) {
            return;
        }
        widths.asked = Some(question.clone());
        let board = self.design.board.clone();
        self.stack_page.widths.working = Some(cx.spawn(async move |this, cx| {
            // More may change at once, and each change lets go of what was asked before.
            cx.background_executor().timer(ms(120)).await;
            let known = cx.background_spawn(async move { work(&board, &question) }).await;
            let _ = this.update(cx, |this, cx| {
                let widths = &mut this.stack_page.widths;
                (widths.known, widths.working) = (Some(known), None);
                cx.notify();
            });
        }));
    }
}

fn question(design: &Design, profiles: &[Profile]) -> Question {
    let tracks = design
        .facts
        .copper
        .iter()
        .filter(|layer| holds_tracks(&design.board, **layer));
    Question {
        stack: design.board.stackup.clone(),
        layers: tracks.map(|&layer| (layer, planes(design, layer))).collect(),
        profiles: profiles.to_vec(),
        limits: limits(design, None),
    }
}

/// A layer marked as a plane is left out.
pub(super) fn holds_tracks(board: &Board, layer: LayerId) -> bool {
    let kind = board.layers.get(layer.0 as usize).map(|layer| layer.kind);
    kind != Some(LayerKind::Copper(ecad_model::CopperUse::Power))
}

fn work(board: &Board, question: &Question) -> Known {
    let first = |problems: Vec<Problem>| problems.first().map_or(String::new(), |problem| problem.text.clone());
    let stack = Stackup::new(board).map_err(first)?;
    let of_layer = |(layer, planes): &(LayerId, Vec<LayerId>)| {
        let fit = |profile| fit(&stack, (*layer, planes), profile, &question.limits);
        (*layer, question.profiles.iter().map(fit).collect())
    };
    Ok(question.layers.iter().map(of_layer).collect())
}

fn fit(stack: &Stackup, (layer, planes): (LayerId, &[LayerId]), profile: &Profile, limits: &Limits) -> Fit {
    if planes.is_empty() {
        return Err("There is no other layer for the current to come back on.".into());
    }
    let thin = *limits.width.start();
    let line = match profile.pair {
        true => Line::pair(layer, thin, profile.gap.unwrap_or(*limits.gap.start()), planes),
        false => Line::single(layer, thin, planes),
    };
    let found = fitting(stack, &line, profile.ohms, profile.gap, limits).map_err(|why| why.text)?;
    let gap = match found.line.arrangement {
        Arrangement::Pair { gap } => Some(gap),
        _ => None,
    };
    Ok((found.line.width, gap))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::example;

    #[test]
    fn a_width_found_has_the_impedance_that_was_asked_for() {
        let design = example::design();
        let question = question(&design, &ecad_sim::Signals::default().profiles);
        let known = work(&design.board, &question).expect("the example says what it is made of");
        assert_eq!(known.len(), question.layers.len());
        let stack = Stackup::new(&design.board).unwrap();
        let mut held = 0;
        for ((layer, fits), (_, planes)) in known.iter().zip(&question.layers) {
            for (fit, profile) in fits.iter().zip(&question.profiles) {
                let Ok((width, gap)) = *fit else { continue };
                let line = match gap {
                    Some(gap) => Line::pair(*layer, width, gap, planes),
                    None => Line::single(*layer, width, planes),
                };
                let answer = ecad_sim::impedance::solve(&stack, &line.section()).unwrap();
                assert!(
                    (answer.main().impedance / profile.ohms - 1.).abs() < 0.005,
                    "{layer:?} {profile:?}"
                );
                held += 1;
            }
        }
        assert!(held > 0);
    }
}
