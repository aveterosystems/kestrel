//! What width, and what gap for a pair, gives an impedance on a layer.

use ecad_model::{CopperUse, LayerId, LayerKind, MM, Nm};
use ecad_sim::{
    Failure, Problem,
    impedance::{Arrangement, Found, Limits, Line, Stackup, find_width, find_width_and_gap, impedance_by_width},
};
use gpui::{AppContext, Context};

use crate::{
    design::Design,
    simulate::signals::{Signal, Work},
    widgets::ms,
    workspace::Workspace,
};

/// The widest track and gap that are looked at.
const WIDEST: Nm = 5 * MM;
const FURTHEST: Nm = MM;
/// The thinnest track and gap most makers can etch, for boards whose rules ask for nothing.
const THINNEST: Nm = 75_000;
/// Places on the chart.
const POINTS: i64 = 17;

/// The question "what width gives this impedance?", and its answer. What the user has not chosen follows the line.
#[derive(Default)]
pub(in crate::simulate) struct Calculator {
    pub paired: Option<bool>,
    pub layer: Option<LayerId>,
    pub ohms: Option<f64>,
    /// Kept as it is if there is one, and otherwise as small as it can be.
    pub gap: Option<Nm>,
    working: Option<Work>,
    asked: Option<Question>,
    pub worked: Option<Worked>,
    /// Where the pointer is on the chart, from 0 at the left to 1.
    pub hover: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::simulate) struct Question {
    pub layer: LayerId,
    pub paired: bool,
    pub ohms: f64,
    pub gap: Option<Nm>,
    pub planes: Vec<LayerId>,
    limits: Limits,
}

pub(in crate::simulate) struct Worked {
    pub question: Question,
    pub found: Result<Found, Problem>,
    /// Widths and the ohms they give, at the gap that was found.
    pub curve: Vec<(Nm, f64)>,
}

impl Calculator {
    pub(in crate::simulate) fn is_working(&self) -> bool {
        self.working.is_some()
    }
}

impl Workspace {
    /// What is asked now: what the user chose, and the rest as the line has it.
    pub(in crate::simulate) fn width_question(&self) -> Option<Question> {
        let lines = &self.simulation.lines;
        let (chosen, own) = (lines.chosen?, &lines.calculator);
        let piece = lines.look.as_ref().map(|l| l.piece);
        let layer = own.layer.or(piece.map(|p| p.layer));
        let layer = layer.or(self.design.facts.copper.first().copied())?;
        let paired = own.paired.unwrap_or(chosen.partner.is_some());
        let of_line = self.target_of(chosen).filter(|_| paired == chosen.partner.is_some());
        let ohms = own.ohms.or(of_line.map(|t| t.ohms));
        let there = piece.filter(|p| p.layer == layer && p.planes.iter().any(Option::is_some));
        Some(Question {
            layer,
            paired,
            ohms: ohms.unwrap_or_else(|| self.common_ohms(chosen, paired)),
            gap: own.gap.filter(|_| paired),
            planes: match there {
                Some(p) => p.planes.into_iter().flatten().collect(),
                None => planes(&self.design, layer),
            },
            limits: limits(&self.design, self.clearance_of(chosen)),
        })
    }

    /// What the class of the line's net asks for.
    fn clearance_of(&self, signal: Signal) -> Option<Nm> {
        let board = &self.design.board;
        let class = board.nets.get(signal.net.0 as usize).map_or(0, |net| net.class);
        board.classes.get(class as usize)?.clearance
    }

    /// What such lines mostly have.
    pub(in crate::simulate) fn common_ohms(&self, signal: Signal, paired: bool) -> f64 {
        let name = self.full_net_name(signal.net).to_uppercase();
        let usb = name.contains("USB") || name.ends_with("D+");
        match (paired, usb) {
            (false, _) => 50.,
            (true, true) => 90.,
            (true, false) => 100.,
        }
    }

    /// Works the width out again if anything it depends on has changed.
    pub(in crate::simulate) fn ask_for_width(&mut self, cx: &mut Context<Self>) {
        let question = self.width_question();
        let calculator = &mut self.simulation.lines.calculator;
        if question == calculator.asked {
            return;
        }
        calculator.asked = question.clone();
        let Some(question) = question else {
            (calculator.working, calculator.worked) = (None, None);
            return;
        };
        let design = self.design.clone();
        calculator.working = Some(Work::new(|_| {
            cx.spawn(async move |this, cx| {
                // Whoever is typing has not finished yet.
                cx.background_executor().timer(ms(150)).await;
                let made = cx.background_spawn(async move { work(&design, question) }).await;
                let _ = this.update(cx, |this, cx| {
                    let calculator = &mut this.simulation.lines.calculator;
                    (calculator.working, calculator.worked) = (None, made.ok());
                    cx.notify();
                });
            })
        }));
        cx.notify();
    }
}

fn work(design: &Design, question: Question) -> Result<Worked, Failure> {
    let stack = Stackup::new(&design.board).map_err(Failure::Problems)?;
    let Question { ohms, limits, .. } = &question;
    let gap = question.gap;
    let line = match question.paired {
        true => Line::pair(
            question.layer,
            *limits.width.start(),
            gap.unwrap_or(*limits.gap.start()),
            &question.planes,
        ),
        false => Line::single(question.layer, *limits.width.start(), &question.planes),
    };
    let found = fitting(&stack, &line, *ohms, gap, limits);
    let (line, middle) = match &found {
        Ok(f) => (f.line.clone(), f.line.width),
        Err(_) => (line, 300_000),
    };
    let (from, to) = ((middle / 2).max(30_000), (middle * 2).min(WIDEST));
    let widths: Vec<Nm> = (0..POINTS).map(|i| from + (to - from) * i / (POINTS - 1)).collect();
    let curve = impedance_by_width(&stack, &line, &widths);
    let curve = curve.map_or(vec![], |ohms| widths.into_iter().zip(ohms).collect());
    Ok(Worked { question, found, curve })
}

/// The line like this one that has the impedance. A pair without a gap to keep is as tight as it can be.
pub(crate) fn fitting(
    stack: &Stackup,
    line: &Line,
    ohms: f64,
    gap: Option<Nm>,
    limits: &Limits,
) -> Result<Found, Problem> {
    match (line.arrangement, gap) {
        (Arrangement::Pair { .. }, None) => find_width_and_gap(stack, line, ohms, limits),
        _ => find_width(stack, line, ohms, limits.width.clone()),
    }
}

/// What the rules of the board allow, and the clearance of a net's class.
pub(crate) fn limits(design: &Design, clearance: Option<Nm>) -> Limits {
    let board = &design.board;
    let least = |all: [Option<Nm>; 2]| all.into_iter().flatten().filter(|v| *v > 0).max().unwrap_or(THINNEST);
    let width = least([board.limits.track_width, None]).min(WIDEST);
    let gap = least([board.limits.clearance, clearance]).min(FURTHEST);
    Limits {
        width: width..=WIDEST,
        gap: gap..=FURTHEST,
    }
}

/// The nearest layer above and below that is there for ground or power, or simply the nearest ones. A layer marked as
/// a plane is one, whatever has been poured on it so far.
pub(crate) fn planes(design: &Design, layer: LayerId) -> Vec<LayerId> {
    let copper = &design.facts.copper;
    let Some(at) = design.copper_at(layer) else {
        return vec![];
    };
    let plane = |i: &usize| {
        let role = design.facts.role.get(*i).map_or("", |r| r);
        let marked = design.board.layers.get(copper[*i].0 as usize).map(|l| l.kind);
        let is_marked = marked == Some(LayerKind::Copper(CopperUse::Power));
        is_marked || role.contains("Ground") || role.contains("Power")
    };
    let (above, below) = ((0..at).rev(), at + 1..copper.len());
    let mut found: Vec<usize> = above
        .clone()
        .find(plane)
        .into_iter()
        .chain(below.clone().find(plane))
        .collect();
    if found.is_empty() {
        found = above.take(1).chain(below.take(1)).collect();
    }
    found.into_iter().map(|i| copper[i]).collect()
}
