//! The Simulate view: asks the solver about the board, paints its answers over the copper and shows their figures.

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::Path,
    sync::Arc,
};

use ecad_model::{LayerId, NetId, Point, Rect as Area, mm};
use ecad_render::{Item as Drawn, Painting, RAMP, Square, Through};
use ecad_sim::{Aim, Background, Failure, Heat, Map, News, Power, Problem, Results, Setup, Study};
use gpui::{
    AnyElement, Context, Div, Entity, FontWeight, IntoElement, ParentElement, SharedString, Stateful, Styled, Task,
    Window, canvas, div, fill, point, prelude::*, px, size,
};
use gpui_base::input::{InputEvent, InputState};

use crate::{
    design::{Design, net_short},
    drawing::{On, Under},
    overlays::{Item, What},
    panels::list_line,
    props::{cells, pairs, row, text},
    supply::{Rail, Supplies, demand, figure, is_ground, rails, written},
    widgets::{button, chooser, field, link, ms, opens},
    workspace::{Sim, View, Workspace},
};

/// A net passes while it loses no more than this share of its voltage, and a board while it stays below this.
const MOST_LOST: f64 = 0.03;
const HOTTEST: f64 = 85.;
/// How many problems the panel lists.
const SOME: usize = 60;
/// How much of a list it shows before the user asks for all.
const FEW: usize = 8;

/// Something the user can type a figure for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Figure {
    Volts(NetId),
    Takes(NetId, usize),
    Watts(usize),
    Air,
    /// The size to take for holes that have none in the file.
    Hole,
}

/// What the solver said, and what it was asked.
struct Answer {
    results: Results,
    setup: Setup,
}

/// What the colours mean.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scale {
    lo: f64,
    /// Where the colours stop, and the highest there is.
    top: f64,
    highest: f64,
    /// From one contour line to the next, or zero.
    step: f64,
}

type Layers = Vec<(LayerId, Through, Vec<Square>)>;

/// A painting on its way to the board, with what it shows.
struct Picture {
    layers: Layers,
    scale: Scale,
    /// The layer that says the most.
    busiest: Option<LayerId>,
}

struct Shown {
    scale: Scale,
    what: Sim,
}

pub struct Simulation {
    pub rails: Vec<Rail>,
    /// The net that is on show.
    net: Option<NetId>,
    setup: Setup,
    unsaved: bool,
    saving: Option<Task<()>>,
    engine: Option<(Background, Task<()>)>,
    /// How many questions there have been, and what the last one asked.
    asked: u64,
    question: Option<(Setup, Study)>,
    /// What the solver is doing now.
    step: Option<&'static str>,
    power: Option<Answer>,
    heat: Option<Answer>,
    problems: Vec<Problem>,
    shown: Option<Shown>,
    painting: Option<Task<()>>,
    /// The layer that says the most should come up with the next picture.
    choose: bool,
    fields: HashMap<Figure, (Entity<InputState>, bool)>,
    /// Parts that had a power when the design was opened, and those the user picked since.
    warm: Vec<usize>,
    /// The lists that show everything, not only the first few.
    all: HashSet<&'static str>,
}

impl Simulation {
    pub fn new(d: &Design) -> Self {
        let mut rails = if d.has_board { rails(d) } else { vec![] };
        let part = |name: &str| d.facts.part_of.get(name).copied();
        // What the setup says goes before what the design suggests.
        for pins in d.setup.sources.iter().map(|s| &s.from) {
            let (Some(net), Some(p)) = (d.board.net(&pins.net), part(&pins.part)) else {
                continue;
            };
            let rail = rail(&mut rails, net);
            rail.source = Some(p);
            rail.loads.retain(|l| *l != p);
        }
        for pins in d.setup.loads.iter().map(|l| &l.from) {
            let (Some(net), Some(p)) = (d.board.net(&pins.net), part(&pins.part)) else {
                continue;
            };
            let rail = rail(&mut rails, net);
            if !rail.loads.contains(&p) {
                rail.loads.push(p);
            }
        }
        // What has figures comes first. The order stays from then on, so that no row moves while it is typed in.
        let named = |n: NetId| d.board.nets.get(n.0 as usize).map(|n| &*n.name);
        let source = |r: &Rail| d.setup.sources.iter().any(|s| Some(&*s.from.net) == named(r.net));
        rails.sort_by_key(|r| !source(r));
        for r in &mut rails {
            let takes = |p: usize| {
                let from = |f: &ecad_sim::Pins| Some(&*f.net) == named(r.net) && part(&f.part) == Some(p);
                d.setup.loads.iter().any(|l| from(&l.from))
            };
            r.loads.sort_by_key(|p| !takes(*p));
        }
        // The first one with a load is the most useful to begin with.
        let fed = |r: &&Rail| d.setup.loads.iter().any(|l| Some(&*l.from.net) == named(r.net));
        Self {
            net: rails.iter().find(fed).or(rails.first()).map(|r| r.net),
            rails,
            setup: d.setup.clone(),
            unsaved: false,
            saving: None,
            engine: None,
            asked: 0,
            question: None,
            step: None,
            power: None,
            heat: None,
            problems: vec![],
            shown: None,
            painting: None,
            choose: true,
            fields: HashMap::new(),
            warm: d.setup.parts.iter().filter_map(|p| part(&p.part)).collect(),
            all: HashSet::new(),
        }
    }

    fn rail(&self) -> Option<&Rail> {
        self.rails.iter().find(|r| Some(r.net) == self.net)
    }

    /// What has to be worked out for a view, or `None` while there is nothing to work with.
    fn study(&self, what: Sim) -> Option<Study> {
        let takes = |l: &ecad_sim::Load| {
            let (ecad_sim::Demand::Amps(v) | ecad_sim::Demand::Watts(v)) = l.draws;
            v > 0.
        };
        let powered = !self.setup.sources.is_empty() && self.setup.loads.iter().any(takes);
        let warm = self.setup.parts.iter().any(|p| p.watts > 0.);
        match what {
            Sim::Drop | Sim::Current => powered.then_some(Study::Power),
            Sim::Heat if powered => Some(Study::Both),
            Sim::Heat => warm.then_some(Study::Heat),
            Sim::Signals => None,
        }
    }

    fn answer(&self, what: Sim) -> Option<&Answer> {
        match what {
            Sim::Drop | Sim::Current => self.power.as_ref(),
            Sim::Heat => self.heat.as_ref(),
            Sim::Signals => None,
        }
    }

    /// The most voltage any part on a net loses, and which part, with the voltage of the net itself.
    fn worst(&self, net: &str) -> Option<(f64, String, f64)> {
        let a = self.power.as_ref()?;
        let p = a.results.power.as_ref()?;
        let volts = volts_of(a, p, net)?;
        let lost = losses(a, p, net, volts);
        let (part, most) = lost.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
        Some((most, part, volts))
    }
}

fn rail(all: &mut Vec<Rail>, net: NetId) -> &mut Rail {
    let at = all.iter().position(|r| r.net == net).unwrap_or_else(|| {
        all.push(Rail {
            net,
            volts: None,
            source: None,
            loads: vec![],
        });
        all.len() - 1
    });
    &mut all[at]
}

/// Volts at the pins of what feeds a net.
fn volts_of(a: &Answer, p: &Power, net: &str) -> Option<f64> {
    let at = a.setup.sources.iter().position(|s| s.from.net == net)?;
    p.sources.get(at).map(|s| s.volts)
}

/// The volts each part on a net loses on the way there and back.
fn losses(a: &Answer, p: &Power, net: &str, volts: f64) -> Vec<(String, f64)> {
    let on = a.setup.loads.iter().zip(&p.loads).filter(|(l, _)| l.from.net == net);
    on.map(|(l, r)| (l.from.part.clone(), volts.abs() - r.volts.abs()))
        .collect()
}

fn values(m: &Map) -> impl Iterator<Item = f64> + '_ {
    m.squares().flat_map(|s| s.values)
}

/// How much there is to see on a layer: how far its voltage spreads, and over how much copper.
fn telling(m: &Map) -> f64 {
    let (mut area, mut sum, mut squares) = (0., 0., 0.);
    for s in m.squares() {
        let (a, v) = (s.covered * s.side * s.side, s.values.iter().sum::<f64>() / 4.);
        area += a;
        sum += a * v;
        squares += a * v * v;
    }
    let spread = (squares / area - (sum / area).powi(2)).max(0.).sqrt();
    if area > 0. { spread * area.sqrt() } else { 0. }
}

fn picture_of_power(p: &Power, net: NetId, ground: bool, current: bool) -> Option<Picture> {
    let maps: Vec<&Map> = p.maps.iter().filter(|m| m.net == Some(net)).collect();
    // Ground rises towards the parts, and every other net falls.
    let far = |v: f64| if ground { v } else { -v.abs() };
    let lo = maps.iter().flat_map(|m| values(m)).map(far).fold(f64::MAX, f64::min);
    let of = |v: f64| far(v) - lo;
    let busiest = maps
        .iter()
        .max_by(|a, b| telling(a).total_cmp(&telling(b)))
        .map(|m| m.layer);
    let (top, highest) = if current {
        let mut all: Vec<(f64, f64)> = maps
            .iter()
            .flat_map(|m| m.squares().map(|s| (s.density, s.covered * s.side * s.side)))
            .collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        // A few tiny squares beside pads are very dense, and would leave no colour for the rest.
        let whole: f64 = all.iter().map(|a| a.1).sum();
        let mut sum = 0.;
        let stop = all.iter().find(|a| {
            sum += a.1;
            sum >= whole * 0.995
        });
        (stop?.0, all.last()?.0)
    } else {
        let hi = maps.iter().flat_map(|m| values(m)).map(of).fold(0., f64::max);
        (hi, hi)
    };
    let top = top.max(1e-12);
    let layer = |m: &&Map| {
        let of = |v: f64| (of(v) / top) as f32;
        let squares = if current {
            let all = m.squares().zip(m.densities());
            all.map(|(s, d)| square(&s, d.map(|d| d / top as f32))).collect()
        } else {
            m.squares().map(|s| square(&s, s.values.map(of))).collect()
        };
        (m.layer, Through::Nets, squares)
    };
    (!maps.is_empty()).then(|| Picture {
        layers: maps.iter().map(layer).collect(),
        scale: Scale {
            lo: 0.,
            top,
            highest,
            step: 0.,
        },
        busiest,
    })
}

fn picture_of_heat(h: &Heat) -> Option<Picture> {
    let all = || h.maps.iter().flat_map(values);
    let (lo, hi) = all().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    if h.maps.is_empty() || !(hi - lo).is_finite() {
        return None;
    }
    let steps = [0.1, 0.2, 0.5, 1., 2., 5., 10., 20.];
    let step = steps.into_iter().find(|s| (hi - lo) / s <= 12.).unwrap_or(50.);
    // The scale starts on a line, so that every line is a round number.
    let lo = (lo / step).floor() * step;
    let top = hi.max(lo + step);
    let of = |v: f64| ((v - lo) / (top - lo)) as f32;
    let layer = |(i, m): (usize, &Map)| {
        // The board comes before the copper on it.
        let board = h.maps[i + 1..].iter().any(|n| n.layer == m.layer);
        let through = if board { Through::Board } else { Through::Copper };
        (
            m.layer,
            through,
            m.squares().map(|s| square(&s, s.values.map(of))).collect(),
        )
    };
    Some(Picture {
        layers: h.maps.iter().enumerate().map(layer).collect(),
        scale: Scale {
            lo,
            top,
            highest: hi,
            step,
        },
        busiest: None,
    })
}

fn square(s: &ecad_sim::MapSquare, values: [f32; 4]) -> Square {
    Square {
        min: s.min,
        side: s.side,
        values,
    }
}

fn show(what: Sim, v: f64) -> String {
    match what {
        Sim::Heat => format!("{v:.1} °C"),
        Sim::Current => format!("{v:.1} A/mm²"),
        _ => millivolts(v),
    }
}

fn millivolts(v: f64) -> String {
    match v.abs() {
        a if a >= 1. => format!("{v:.2} V"),
        a if a < 0.01 => format!("{:.2} mV", v * 1e3),
        _ => format!("{:.1} mV", v * 1e3),
    }
}

/// Writes beside the old file first, so a crash cannot leave half a file.
fn write(setup: &Setup, path: &Path) -> io::Result<()> {
    let part = path.with_extension("part");
    fs::write(&part, setup.to_json())?;
    fs::rename(part, path)
}

impl Workspace {
    fn sim_net_name(&self, net: NetId) -> String {
        let n = self.design.board.nets.get(net.0 as usize);
        n.map_or(String::new(), |n| n.name.to_string())
    }

    fn sim_reference(&self, part: usize) -> String {
        let f = self.design.board.footprints.get(part);
        f.map_or(String::new(), |f| f.reference().to_owned())
    }

    /// Goes to another kind of result, or comes into the view.
    pub fn simulate(&mut self, what: Sim, cx: &mut Context<Self>) {
        self.sim = what;
        self.simulation.choose = true;
        self.set_view(View::Simulate, cx);
        self.sim_ask(cx);
        self.sim_paint(cx);
        cx.notify();
    }

    /// Takes the results off the board again.
    pub fn sim_leave(&mut self, cx: &mut Context<Self>) {
        self.simulation.painting = None;
        self.simulation.shown = None;
        self.board(cx, |b| b.painting = None);
    }

    /// Asks the solver, unless it has already answered this or is working on it.
    fn sim_ask(&mut self, cx: &mut Context<Self>) {
        let s = &mut self.simulation;
        let Some(study) = s.study(self.sim).filter(|_| self.design.has_board) else {
            if let Some(e) = &s.engine {
                e.0.stop();
            }
            (s.step, s.question) = (None, None);
            s.problems.clear();
            return;
        };
        let known = s.answer(self.sim).is_some_and(|a| a.results.last && a.setup == s.setup);
        let asked = s.question.as_ref().is_some_and(|(setup, was)| {
            *setup == s.setup && (*was == study || (*was == Study::Both && s.problems.is_empty()))
        });
        if known || asked {
            return;
        }
        s.asked += 1;
        s.question = Some((s.setup.clone(), study));
        s.step = Some("Starting");
        // The test clock allows no other threads, so there a test answers the question itself.
        if cfg!(not(test)) {
            self.sim_send(study, cx);
        }
    }

    fn sim_send(&mut self, study: Study, cx: &mut Context<Self>) {
        let s = &mut self.simulation;
        if s.engine.is_none() {
            let (send, news) = async_channel::unbounded();
            let made = Background::new(move |n, what| {
                // Nobody listens any more once the window is gone.
                let _ = send.try_send((n, what));
            });
            let engine = match made {
                Ok(e) => e,
                Err(e) => {
                    (s.step, s.question) = (None, None);
                    s.asked -= 1;
                    self.flash(format!("The solver could not be started: {e}"), cx);
                    return;
                }
            };
            let listen = cx.spawn(async move |this, cx| {
                while let Ok((n, what)) = news.recv().await {
                    if this.update(cx, |this, cx| this.sim_news(n, what, cx)).is_err() {
                        return;
                    }
                }
            });
            s.engine = Some((engine, listen));
        }
        if let Some((e, _)) = &s.engine {
            e.ask(&self.design.board, s.setup.clone(), study, Aim::default());
        }
    }

    fn sim_news(&mut self, number: u64, news: News, cx: &mut Context<Self>) {
        let s = &mut self.simulation;
        // Words from a question that has been replaced since.
        if number != s.asked {
            return;
        }
        let Some((setup, _)) = s.question.clone() else { return };
        match news {
            News::Step(what) => s.step = Some(what),
            News::Answer(results) => {
                s.problems.clear();
                if results.last {
                    (s.step, s.question) = (None, None);
                }
                let answer = |setup| Answer {
                    results: results.clone(),
                    setup,
                };
                if results.power.is_some() {
                    s.power = Some(answer(setup.clone()));
                }
                if results.heat.is_some() {
                    s.heat = Some(answer(setup));
                }
                self.sim_paint(cx);
            }
            News::Failed(why) => {
                s.step = None;
                s.problems = match why {
                    Failure::Problems(p) => p,
                    Failure::Stopped => vec![],
                    Failure::NotSolved => vec![Problem {
                        text: "The equations did not settle, so there are no figures. Please report this board.".into(),
                        at: None,
                    }],
                };
                if self.sim == Sim::Heat {
                    s.heat = None;
                } else {
                    s.power = None;
                }
                self.sim_paint(cx);
            }
        }
        cx.notify();
    }

    /// Paints what is on show, away from the interface thread.
    fn sim_paint(&mut self, cx: &mut Context<Self>) {
        let (what, s) = (self.sim, &self.simulation);
        let results = s.answer(what).map(|a| a.results.clone());
        let net = s.net.unwrap_or_default();
        let (Some(results), View::Simulate) = (results, self.view) else {
            self.sim_leave(cx);
            return;
        };
        let ground = is_ground(&self.sim_net_name(net));
        let scene = self.design.scene.clone();
        let made = cx.background_spawn(async move {
            let picture = if what == Sim::Heat {
                picture_of_heat(results.heat.as_ref()?)
            } else {
                picture_of_power(results.power.as_ref()?, net, ground, what == Sim::Current)
            }?;
            let Scale { lo, top, step, .. } = picture.scale;
            let nets: &[NetId] = if what == Sim::Heat { &[] } else { &[net] };
            let painting = scene.paint(nets, picture.layers, (step / (top - lo)) as f32);
            Some((Arc::new(painting), picture.scale, picture.busiest))
        });
        self.simulation.painting = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| match made {
                Some((painting, scale, busiest)) => this.sim_show(painting, Shown { scale, what }, busiest, cx),
                None => this.sim_leave(cx),
            });
        }));
    }

    fn sim_show(&mut self, painting: Arc<Painting>, shown: Shown, busiest: Option<LayerId>, cx: &mut Context<Self>) {
        self.simulation.shown = Some(shown);
        self.board(cx, |b| b.painting = Some(painting));
        if std::mem::take(&mut self.simulation.choose)
            && let Some(l) = busiest.and_then(|l| self.design.copper_at(l))
        {
            self.set_layer(l, cx);
        }
        cx.notify();
    }

    fn sim_net(&mut self, net: NetId, cx: &mut Context<Self>) {
        self.simulation.net = Some(net);
        self.simulation.choose = true;
        self.sim_paint(cx);
        cx.notify();
    }

    // ---- what the user says ----

    /// Changes the setup, keeps it, and asks again.
    fn sim_change(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Supplies)) {
        let design = self.design.clone();
        let before = self.simulation.setup.clone();
        f(&mut Supplies {
            design: &design,
            setup: &mut self.simulation.setup,
        });
        if self.simulation.setup != before {
            self.simulation.unsaved = true;
            self.simulation.saving = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(ms(500)).await;
                let _ = this.update(cx, |this, cx| {
                    if let Err(e) = this.save_setup() {
                        this.flash(format!("The simulation setup could not be saved: {e}"), cx);
                    }
                });
            }));
        }
        self.sim_ask(cx);
        cx.notify();
    }

    /// Saves the simulation setup beside the project, if it changed.
    pub fn save_setup(&mut self) -> io::Result<()> {
        if let (true, Some(path)) = (self.simulation.unsaved, &self.design.setup_file) {
            write(&self.simulation.setup, path)?;
        }
        self.simulation.unsaved = false;
        Ok(())
    }

    fn sim_typed(&mut self, what: Figure, typed: &str, cx: &mut Context<Self>) {
        let typed = typed.trim();
        let blank = typed.is_empty();
        let rail = |this: &Self, net| this.simulation.rails.iter().find(|r| r.net == net).cloned();
        let good = match what {
            Figure::Volts(net) => {
                let v = figure(typed).filter(|v| (0.001..=10_000.).contains(&v.abs()));
                if let (Some(v), Some(mut r)) = (v, rail(self, net)) {
                    r.volts = Some(v);
                    self.simulation
                        .rails
                        .iter_mut()
                        .filter(|o| o.net == net)
                        .for_each(|o| *o = r.clone());
                    let used = self.sim_feeds(net).is_some() || self.sim_drawn(&r);
                    if let (Some(part), true) = (r.source, used) {
                        self.sim_change(cx, |s| s.feed(net, part, v));
                    }
                }
                v.is_some()
            }
            Figure::Takes(net, part) => {
                let v = demand(typed);
                if let (true, Some(r)) = (v.is_some() || blank, rail(self, net)) {
                    self.sim_change(cx, |s| s.draw(&r, part, v));
                }
                v.is_some() || blank
            }
            Figure::Watts(part) => {
                let v = figure(typed.trim_end_matches(['W', 'w'])).filter(|v| (0. ..=10_000.).contains(v));
                if v.is_some() || blank {
                    self.sim_change(cx, |s| s.warm(part, v));
                }
                v.is_some() || blank
            }
            Figure::Air => {
                let v = figure(typed).filter(|v| (-60. ..=150.).contains(v));
                if let Some(v) = v {
                    self.sim_change(cx, |s| s.setup.air.ambient_c = v);
                }
                v.is_some()
            }
            Figure::Hole => {
                let v = figure(typed.trim_end_matches("mm")).filter(|v| (0.05..=10.).contains(v));
                if v.is_some() || blank {
                    self.sim_change(cx, |s| s.setup.copper.unset_hole_mm = v);
                }
                v.is_some() || blank
            }
        };
        if let Some(f) = self.simulation.fields.get_mut(&what) {
            f.1 = !good;
        }
        cx.notify();
    }

    /// What the setup says feeds a net.
    fn sim_feeds(&self, net: NetId) -> Option<&ecad_sim::Supply> {
        let name = self.sim_net_name(net);
        self.simulation.setup.sources.iter().find(|s| s.from.net == name)
    }

    /// Something already takes current from a net.
    fn sim_drawn(&self, r: &Rail) -> bool {
        let name = self.sim_net_name(r.net);
        self.simulation.setup.loads.iter().any(|l| l.from.net == name)
    }

    fn sim_source(&mut self, net: NetId, part: usize, cx: &mut Context<Self>) {
        let rail = rail(&mut self.simulation.rails, net);
        rail.source = Some(part);
        rail.loads.retain(|l| *l != part);
        let volts = rail.volts;
        let volts = self.sim_feeds(net).map(|s| s.volts).or(volts);
        match volts {
            Some(v) => self.sim_change(cx, |s| s.feed(net, part, v)),
            None => cx.notify(),
        }
    }

    /// A click on the board adds a part to the list that is on show, or goes to another power net.
    pub fn sim_click(&mut self, thing: Option<Drawn>, cx: &mut Context<Self>) {
        let part = match thing {
            Some(Drawn::Footprint(p) | Drawn::Pad(p, _) | Drawn::Property(p, _) | Drawn::PartText(p, _)) => {
                Some(p as usize)
            }
            _ => None,
        };
        match (self.sim, part) {
            (Sim::Heat, Some(p)) => {
                if !self.sim_warm().contains(&p) {
                    self.simulation.warm.insert(0, p);
                }
                let name = self.sim_reference(p);
                self.flash(format!("Give {name} a power in the list."), cx);
            }
            (Sim::Drop | Sim::Current, Some(p)) => {
                let Some(net) = self.simulation.net else { return };
                let on = self.design.board.footprints[p].pads.iter().any(|d| d.net == net);
                let (name, about) = (self.sim_reference(p), self.design.net_name(net));
                let rail = rail(&mut self.simulation.rails, net);
                if !on {
                    self.flash(format!("{name} has no pin on {about}."), cx);
                } else if rail.source != Some(p) && !rail.loads.contains(&p) {
                    rail.loads.insert(0, p);
                    self.flash(format!("Give {name} a current in the list."), cx);
                }
            }
            (Sim::Drop | Sim::Current, None) => {
                let net = thing.map(|t| self.design.scene.net(t)).filter(|n| *n != NetId::NONE);
                if let Some(net) = net.filter(|n| Some(*n) != self.simulation.net) {
                    if !is_ground(&self.sim_net_name(net)) {
                        rail(&mut self.simulation.rails, net);
                    }
                    self.sim_net(net, cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// Goes to a place on the board.
    fn sim_go(&mut self, at: Point, layer: Option<LayerId>, cx: &mut Context<Self>) {
        if let Some(l) = layer.and_then(|l| self.design.copper_at(l)) {
            self.set_layer(l, cx);
        }
        let area = Area::around([at]).grown(mm(4.));
        self.board(cx, |b| b.eye.reveal(area, crate::board::CLOSE));
        cx.notify();
    }

    fn sim_part(&mut self, part: usize, cx: &mut Context<Self>) {
        let area = self.design.scene.item_bounds(Drawn::Footprint(part as u32));
        self.board(cx, |b| b.eye.reveal(area, crate::board::CLOSE));
        cx.notify();
    }

    // ---- what the user sees ----

    /// The value under the pointer.
    pub fn sim_note(&self) -> Option<Under> {
        let (_, at) = self.pointer.filter(|p| p.0 == On::Board)?;
        let shown = self.simulation.shown.as_ref()?;
        let results = &self.simulation.answer(shown.what)?.results;
        let d = &self.design;
        let active = d.facts.copper.get(self.shows.layer).copied()?;
        if shown.what == Sim::Heat {
            let v = results.heat.as_ref()?.at(active, at)?;
            return Some(Under {
                name: show(shown.what, v),
                about: format!("On {}", d.layer_name(active)),
            });
        }
        let power = results.power.as_ref()?;
        let net = self.simulation.net?;
        let on = |l: LayerId| {
            let seen = d.copper_at(l).and_then(|i| self.shows.seen.get(i)).copied();
            let map = power.maps.iter().find(|m| m.net == Some(net) && m.layer == l)?;
            map.at(at).filter(|_| seen == Some(true)).map(|v| (l, v))
        };
        let all = d.facts.copper.iter().copied();
        let (layer, (volts, density)) = on(active).or_else(|| all.filter(|l| *l != active).find_map(on))?;
        let name = d.layer_name(layer);
        Some(if shown.what == Sim::Current {
            Under {
                name: show(shown.what, density),
                about: format!("On {name}"),
            }
        } else {
            Under {
                name: format!("{volts:.4} V"),
                about: format!("On {name}"),
            }
        })
    }

    /// What the colours mean, over a corner of the board.
    pub fn sim_scale(&self) -> Option<Div> {
        let s = self.simulation.shown.as_ref()?;
        let Scale { lo, top, highest, .. } = s.scale;
        let steps = (0..5).rev().map(|k| {
            let v = lo + (top - lo) * f64::from(k) / 4.;
            let more = if k == 4 && highest > top * 1.001 { "≥ " } else { "" };
            div().child(format!("{more}{}", show(s.what, v)))
        });
        let colour = |c: [f32; 4]| {
            gpui::Hsla::from(gpui::Rgba {
                r: c[0],
                g: c[1],
                b: c[2],
                a: c[3],
            })
        };
        let bar = canvas(
            |_, _, _| {},
            move |b, _, window, _| {
                // One line a pixel, so the colours are mixed just as they are on the board.
                let count = f32::from(b.size.height).round().max(1.) as usize;
                for i in 0..count {
                    let k = 4. * (1. - (i as f32 + 0.5) / count as f32);
                    let first = (k as usize).min(3);
                    let part = k - first as f32;
                    let mixed = [0, 1, 2, 3].map(|c| RAMP[first][c] + (RAMP[first + 1][c] - RAMP[first][c]) * part);
                    let line = gpui::Bounds::new(b.origin + point(px(0.), px(i as f32)), size(b.size.width, px(1.)));
                    window.paint_quad(fill(line, colour(mixed)));
                }
            },
        );
        let t = &self.t;
        Some(
            div()
                .absolute()
                .right(px(14.))
                .top(px(14.))
                .flex()
                .gap(px(8.))
                .px(px(11.))
                .py(px(16.))
                .rounded(px(12.))
                .bg(t.float.opacity(0.88))
                .shadow(t.edge())
                .text_size(px(12.))
                .text_color(t.ink2)
                .child(bar.w(px(8.)).h(px(150.)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .justify_between()
                        .my(px(-8.))
                        .line_height(px(16.))
                        .children(steps),
                ),
        )
    }

    /// A box to type a figure in, made when it is first shown.
    fn sim_field(
        &mut self,
        what: Figure,
        name: impl Into<SharedString>,
        value: impl FnOnce(&Self) -> String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if !self.simulation.fields.contains_key(&what) {
            let value = value(self);
            let name = name.into();
            let made = cx.new(|cx| {
                let mut s = InputState::new(window, cx).placeholder("–");
                s.set_accessibility(
                    gpui_base::input::InputAccessibility::new(Some(gpui::Role::TextInput)).with_label(Some(name)),
                );
                s.set_value(value, window, cx);
                s
            });
            cx.subscribe_in(&made, window, move |this, input, e: &InputEvent, _, cx| {
                if matches!(e, InputEvent::Change) {
                    let typed = input.read(cx).value().to_string();
                    this.sim_typed(what, &typed, cx);
                }
            })
            .detach();
            self.simulation.fields.insert(what, (made, false));
        }
        let (state, bad) = &self.simulation.fields[&what];
        let err = self.t.err;
        field(state, &self.t, window, cx)
            .h(px(21.))
            .px(px(6.))
            .rounded(px(5.))
            .when(*bad, |s| s.border_color(err))
    }

    fn verdict(&self, good: bool) -> Div {
        div()
            .relative()
            .flex_none()
            .font_weight(FontWeight::MEDIUM)
            .text_color(if good { self.t.ok } else { self.t.err })
            .child(if good { "Pass" } else { "Fail" })
    }

    fn sim_line(&self, net: NetId, cx: &mut Context<Self>) -> Stateful<Div> {
        let s = &self.simulation;
        let full = self.sim_net_name(net);
        let worst = s.worst(&full);
        let on = self.view == View::Simulate && self.sim != Sim::Heat && s.net == Some(net);
        let small = worst.as_ref().map_or(String::new(), |(lost, _, volts)| {
            format!("{} of {:.0} mV", figure_of(lost * 1e3), MOST_LOST * volts.abs() * 1e3)
        });
        let verdict = worst.map(|(lost, _, volts)| self.verdict(lost <= MOST_LOST * volts.abs()));
        list_line(
            ("rail", net.0 as usize),
            net_short(&full),
            small,
            on,
            self.row(),
            &self.t,
        )
        .when(on, |s| s.bg(self.t.pick))
        .children(verdict)
        .on_click(cx.listener(move |this, _, _, cx| {
            if this.view != View::Simulate || this.sim == Sim::Heat {
                this.simulate(Sim::Drop, cx);
            }
            this.sim_net(net, cx);
        }))
    }

    /// Results against their limits, for the list of what is right and wrong with the board.
    pub fn sim_health(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = &self.simulation;
        let solved = |r: &&Rail| s.worst(&self.sim_net_name(r.net)).is_some();
        let mut rows: Vec<Stateful<Div>> = s
            .rails
            .iter()
            .filter(solved)
            .map(|r| self.sim_line(r.net, cx))
            .collect();
        let heat = s
            .heat
            .as_ref()
            .and_then(|a| a.results.heat.as_ref()?.hottest.first().cloned());
        rows.extend(heat.map(|h| {
            let small = format!("{:.1} of {HOTTEST:.0} °C", h.celsius);
            list_line("hottest", "Hottest point", small, false, self.row(), &self.t)
                .child(self.verdict(h.celsius <= HOTTEST))
                .on_click(cx.listener(|this, _, _, cx| this.simulate(Sim::Heat, cx)))
        }));
        if !rows.is_empty() {
            return vec![Self::wide(rows)];
        }
        let say = |s: &'static str| div().text_color(self.t.ink2).child(s).into_any_element();
        if !self.design.has_board {
            return vec![say("There is no board to simulate.")];
        }
        let start = link("simulate", "Set up power and heat", &self.t)
            .on_click(cx.listener(|this, _, _, cx| this.simulate(Sim::Drop, cx)));
        vec![
            say("Nothing has been solved."),
            div().flex().child(start).into_any_element(),
        ]
    }

    /// The parts that can be given a power: those that have one or were picked, and then those that take current.
    fn sim_warm(&self) -> Vec<usize> {
        let (s, d) = (&self.simulation, &self.design);
        let mut out: Vec<usize> = s.warm.clone();
        let mut rest: Vec<usize> = s.rails.iter().flat_map(|r| &r.loads).copied().collect();
        rest.sort_by_key(|p| d.facts.part_list.iter().position(|q| q == p));
        out.extend(rest);
        let mut seen = HashSet::new();
        out.retain(|p| seen.insert(*p));
        out
    }

    /// The first few of a list, those the user has to do with, and a way to see the rest.
    fn sim_few<T: Copy>(
        &self,
        id: &'static str,
        list: Vec<T>,
        keep: impl Fn(T) -> bool,
        cx: &mut Context<Self>,
    ) -> (Vec<T>, Option<AnyElement>) {
        let (all, count) = (self.simulation.all.contains(id), list.len());
        let few = list.into_iter().enumerate();
        let few: Vec<T> = few.filter(|(i, v)| all || *i < FEW || keep(*v)).map(|v| v.1).collect();
        let more = (few.len() < count || (all && count > FEW)).then(|| {
            let words = if all {
                "Show fewer".to_owned()
            } else {
                format!("Show all {count}")
            };
            let link = link(id, words, &self.t).on_click(cx.listener(move |this, _, _, cx| {
                let all = &mut this.simulation.all;
                if !all.remove(id) {
                    all.insert(id);
                }
                cx.notify();
            }));
            div().flex().mt(px(4.)).child(link).into_any_element()
        });
        (few, more)
    }

    fn sim_nearest(&self, at: Point) -> String {
        let d = &self.design;
        let away = |p: &&usize| {
            let r = d.scene.item_bounds(Drawn::Footprint(**p as u32));
            // Inside a part comes first, and there the one whose middle is nearest.
            let edge = Point::new(at.x.clamp(r.min.x, r.max.x), at.y.clamp(r.min.y, r.max.y));
            let middle = Point::new(r.min.x.midpoint(r.max.x), r.min.y.midpoint(r.max.y));
            (edge.distance(at) as i64, middle.distance(at) as i64)
        };
        let near = d.facts.part_list.iter().min_by_key(away);
        near.map_or(String::new(), |p| format!(" near {}", self.sim_reference(*p)))
    }

    fn sim_head(&self, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.simulation;
        let (title, about) = match self.sim {
            Sim::Current => (
                "Current",
                "Give at least one part a current to see how it spreads through the copper.",
            ),
            Sim::Heat => (
                "Heat",
                "Give at least one part a power, or a net a load, to see how warm the board gets.",
            ),
            Sim::Signals => ("Signals", "Signals cannot be simulated yet."),
            Sim::Drop => (
                "Voltage drop",
                "Give at least one part a current to see how much voltage is lost on the way.",
            ),
        };
        if !s.problems.is_empty() {
            return self.heading(
                "Not solved",
                "Put this right first, then it runs again by itself.",
                vec![],
            );
        }
        let Some(a) = s.answer(self.sim) else {
            return match s.step {
                Some(step) => self.heading("Solving…", format!("{step}."), vec![]),
                None => self.heading(title, about, vec![]),
            };
        };
        let go = |at: Point, layer, cx: &mut Context<Self>| {
            vec![button("go", "Go to", &self.t).on_click(cx.listener(move |this, _, _, cx| this.sim_go(at, layer, cx)))]
        };
        let net = s.net.unwrap_or_default();
        let full = self.sim_net_name(net);
        match self.sim {
            Sim::Heat => {
                let hot = a.results.heat.as_ref().and_then(|h| h.hottest.first());
                hot.map(|h| {
                    let about = format!("Hottest point,{}", self.sim_nearest(h.at));
                    self.heading(show(Sim::Heat, h.celsius), about, go(h.at, Some(h.layer), cx))
                })
            }
            Sim::Current => {
                let worst = a
                    .results
                    .power
                    .as_ref()
                    .and_then(|p| p.worst.iter().find(|w| w.net == net));
                worst.map(|w| {
                    self.heading(
                        show(Sim::Current, w.density),
                        format!("Busiest place,{}. {}.", self.sim_nearest(w.at), w.cause),
                        go(w.at, w.layer, cx),
                    )
                })
            }
            _ => s.worst(&full).map(|(lost, part, volts)| {
                let back = self.sim_feeds(net).is_some_and(|s| s.to.is_some());
                let way = if back { " and back" } else { "" };
                let within = if lost <= MOST_LOST * volts.abs() {
                    "Within"
                } else {
                    "Over"
                };
                let at = self.design.facts.part_of.get(&*part).copied();
                let buttons = at.map(|p| {
                    button("go", "Go to", &self.t).on_click(cx.listener(move |this, _, _, cx| this.sim_part(p, cx)))
                });
                let limit = MOST_LOST * 100.;
                let about = format!("Lost on the way to {part}{way}. {within} the {limit:.0}% limit.");
                self.heading(millivolts(lost), about, buttons.into_iter().collect())
            }),
        }
        .unwrap_or_else(|| {
            let ground = is_ground(&full);
            let about = if ground {
                "The way back to the sources. The colours show how far it rises."
            } else {
                "Nothing takes current from this net yet."
            };
            self.heading(net_short(&full), about, vec![])
        })
    }

    pub fn sim_props(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !self.design.has_board {
            return vec![self.heading("No board", "This design has only a schematic.", vec![])];
        }
        let mut out = vec![self.sim_head(cx)];
        if self.sim == Sim::Signals {
            return out;
        }
        let t = self.t.clone();
        if self.file.is_some() && self.design.setup_file.is_none() {
            let why = "The simulation setup beside this project could not be read. It is left as it is, and nothing you change here is kept.";
            out.push(div().mb(px(12.)).text_color(t.err).child(why).into_any_element());
        }
        let problems = self.simulation.problems.iter().take(SOME).enumerate();
        let problems: Vec<AnyElement> = problems
            .map(|(i, p)| {
                let place = p.at.map(|at| {
                    link(("problem", i), "Go to", &t)
                        .on_click(cx.listener(move |this, _, _, cx| this.sim_go(at, None, cx)))
                });
                let words = div().child(p.text.clone());
                div().mb(px(8.)).child(words).children(place).into_any_element()
            })
            .collect();
        if !problems.is_empty() {
            out.push(self.section("To put right", "", problems, window, cx));
        }
        out.extend(self.sim_holes(window, cx));
        if self.sim == Sim::Heat {
            out.extend(self.heat_sections(window, cx));
        } else {
            out.extend(self.power_sections(window, cx));
        }
        out.extend(self.sim_method(window, cx));
        out
    }

    fn sim_holes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let vias = self.design.board.vias.iter();
        let odd = vias.filter(|v| ecad_sim::odd_hole(v)).count();
        if odd == 0 {
            return None;
        }
        let value = |this: &Self| {
            let size = this.simulation.setup.copper.unset_hole_mm;
            size.map_or(String::new(), |v| v.to_string())
        };
        let size = self.sim_field(Figure::Hole, "Size for unset holes", value, window, cx);
        let facts = vec![("Take as, mm".into(), size.w(px(76.)).into_any_element())];
        let about = format!("{odd} vias have no real hole size in the file.");
        let about = div().mb(px(6.)).text_color(self.t.ink2).child(about).into_any_element();
        let body = vec![about, pairs(&self.t, facts)];
        Some(self.section("Unset holes", "", body, window, cx))
    }

    fn power_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = self.t.clone();
        let grey = |s: &'static str| div().text_color(t.ink3).child(s).into_any_element();
        let say = |s: String| div().mt(px(6.)).text_color(t.ink3).child(s).into_any_element();
        let s = &self.simulation;
        let nets = s.rails.iter().map(|r| r.net).collect();
        let keep = |n| s.net == Some(n) || self.sim_feeds(n).is_some();
        let (mut nets, more) = self.sim_few("rails", nets, keep, cx);
        let power = self.simulation.power.as_ref().and_then(|a| a.results.power.clone());
        let used = power.iter().flat_map(|p| &p.maps).filter_map(|m| m.net);
        let mut grounds: Vec<NetId> = used.filter(|n| is_ground(&self.sim_net_name(*n))).collect();
        grounds.sort_unstable();
        grounds.dedup();
        nets.extend(grounds);
        let lines: Vec<_> = nets.iter().map(|n| self.sim_line(*n, cx)).collect();
        let mut list = vec![];
        if lines.is_empty() {
            list.push(say("No net here looks like a power net.".into()));
        } else {
            list.push(Self::wide(lines));
        }
        list.extend(more);
        list.push(say("Click a track or area on the board to look at another net.".into()));
        let mut out = vec![self.section("Power nets", "", list, window, cx)];

        let Some(rail) = self.simulation.rail().cloned() else {
            return out;
        };
        let full = self.sim_net_name(rail.net);
        let of_net = self.design.net(rail.net).pins.iter().map(|p| p.0);
        let mut on: Vec<usize> = of_net.collect();
        on.sort_unstable();
        on.dedup();
        let source = rail
            .source
            .map_or("Choose a part".to_owned(), |p| self.sim_reference(p));
        let (net, now) = (rail.net, rail.source);
        let choose = opens(
            chooser("source", "Source", source, &t).h(px(21.)),
            cx,
            move |this, at, window, cx| {
                let list = on.iter().map(|&p| {
                    let name = this.sim_reference(p);
                    let item = Item::new(name, move |this, _, cx| this.sim_source(net, p, cx));
                    Some(item.on(now == Some(p)))
                });
                let list = list.collect();
                this.open_over(What::Menu(list, None), at, window, cx);
            },
        );
        let value = move |this: &Self| {
            let v = this.sim_feeds(net).map(|s| s.volts).or(rail.volts);
            v.map_or(String::new(), |v| v.to_string())
        };
        let volts = self.sim_field(Figure::Volts(net), format!("Volts on {full}"), value, window, cx);
        let mut facts = vec![
            ("Source".into(), div().flex().child(choose).into_any_element()),
            ("Volts".into(), volts.w(px(76.)).into_any_element()),
        ];
        let answer = self
            .simulation
            .power
            .as_ref()
            .and_then(|a| Some((a, a.results.power.as_ref()?)));
        let mut lost = HashMap::new();
        let mut stale = false;
        if let Some((a, p)) = answer {
            stale = a.setup != self.simulation.setup;
            if let Some(i) = a.setup.sources.iter().position(|s| s.from.net == full)
                && let Some(s) = p.sources.get(i)
            {
                facts.push(row("Current", format!("{:.3} A", s.amps)));
                lost = losses(a, p, &full, s.volts).into_iter().collect();
            }
            if let Some(to) = self.sim_feeds(net).and_then(|s| s.to.as_ref()) {
                facts.push(row("Goes back to", format!("{} at {}", net_short(&to.net), to.part)));
            }
            let heat: f64 = p.layers.iter().filter(|l| l.net == net).map(|l| l.watts).sum();
            facts.push(row("Lost as heat", format!("{} mW", figure_of(heat * 1e3))));
        }
        out.push(self.section("Supply", net_short(&full), vec![pairs(&t, facts)], window, cx));

        if self.sim == Sim::Current {
            let places = power.iter().flat_map(|p| &p.worst).filter(|w| w.net == net).enumerate();
            let rows: Vec<Stateful<Div>> = places
                .map(|(i, w)| {
                    let (at, layer) = (w.at, w.layer);
                    let small = show(Sim::Current, w.density);
                    let on = layer.map_or("in a hole".to_owned(), |l| format!("on {}", self.design.layer_name(l)));
                    let name = format!("{on}{}", self.sim_nearest(at));
                    let name = name[..1].to_uppercase() + &name[1..];
                    list_line(("busy", i), name, small, false, self.row(), &t)
                        .on_click(cx.listener(move |this, _, _, cx| this.sim_go(at, layer, cx)))
                })
                .collect();
            if !rows.is_empty() {
                out.push(self.section("Busiest places", "", vec![Self::wide(rows)], window, cx));
            }
        }

        let mut table =
            vec![cells(vec![(0., grey("Part")), (-62., grey("mV lost")), (70., grey("Amps"))]).into_any_element()];
        let loads = &self.simulation.setup.loads;
        let given: Vec<&str> = loads
            .iter()
            .filter(|l| l.from.net == full)
            .map(|l| &*l.from.part)
            .collect();
        let keep = |p| given.contains(&&*self.sim_reference(p));
        let (loads, more) = self.sim_few("loads", rail.loads, keep, cx);
        for p in loads {
            let name = self.sim_reference(p);
            let load = name.clone();
            let from = full.clone();
            let value = move |this: &Self| {
                let l = &this.simulation.setup.loads;
                let l = l.iter().find(|l| l.from.part == load && l.from.net == from);
                l.map_or(String::new(), |l| written(l.draws))
            };
            let typed = self.sim_field(
                Figure::Takes(net, p),
                format!("Current {name} takes"),
                value,
                window,
                cx,
            );
            let drop = lost.get(&name).map_or("–".to_owned(), |v| figure_of(v * 1e3));
            let drop = div().when(stale, |s| s.opacity(0.5)).child(drop);
            table.push(self.sim_part_line(p, drop.into_any_element(), typed, cx));
        }
        table.extend(more);
        table.push(say("Click a part on the board to add it.".into()));
        out.push(self.section("Loads", "", table, window, cx));
        out
    }

    fn heat_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = self.t.clone();
        let grey = |s: &'static str| div().text_color(t.ink3).child(s).into_any_element();
        let say = |s: String| div().mt(px(6.)).text_color(t.ink3).child(s).into_any_element();
        let heat = self.simulation.heat.as_ref();
        let stale = heat.is_some_and(|a| a.setup != self.simulation.setup);
        let heat = heat.and_then(|a| a.results.heat.clone());
        let all = self.sim_warm();
        let mut table =
            vec![cells(vec![(0., grey("Part")), (-62., grey("°C")), (70., grey("Watts"))]).into_any_element()];
        let s = &self.simulation;
        let keep = |p| s.warm.contains(&p) || s.setup.parts.iter().any(|l| l.part == self.sim_reference(p));
        let (all, more) = self.sim_few("warm", all, keep, cx);
        for p in all {
            let name = self.sim_reference(p);
            let part = name.clone();
            let value = move |this: &Self| {
                let l = this.simulation.setup.parts.iter().find(|l| l.part == part);
                l.map_or(String::new(), |l| l.watts.to_string())
            };
            let typed = self.sim_field(Figure::Watts(p), format!("Power {name} gives off"), value, window, cx);
            let known = heat.as_ref().and_then(|h| h.parts.iter().find(|r| r.part == name));
            let warm = known.map_or("–".to_owned(), |r| format!("{:.1}", r.hottest));
            let warm = div().when(stale, |s| s.opacity(0.5)).child(warm);
            table.push(self.sim_part_line(p, warm.into_any_element(), typed, cx));
        }
        table.extend(more);
        table.push(say("Click a part on the board to add it.".into()));
        let watts = |v: f64| format!("{} W", figure_of(v));
        let total = heat
            .as_ref()
            .map_or(String::new(), |h| watts(h.from_parts + h.from_copper));
        let mut out = vec![self.section("Heat sources", total, table, window, cx)];
        let value = |this: &Self| this.simulation.setup.air.ambient_c.to_string();
        let air = self.sim_field(Figure::Air, "Air temperature", value, window, cx);
        let still = if self.simulation.setup.air.speed > 0. {
            "Moving air, both sides"
        } else {
            "Still air, both sides"
        };
        let mut facts = vec![
            ("Air, °C".into(), air.w(px(76.)).into_any_element()),
            row("Cooling", still),
        ];
        facts.extend(heat.map(|h| row("From copper", watts(h.from_copper))));
        out.push(self.section("Surroundings", "", vec![pairs(&t, facts)], window, cx));
        out
    }

    fn sim_part_line(&self, p: usize, value: AnyElement, typed: Div, cx: &mut Context<Self>) -> AnyElement {
        let name = self.sim_reference(p);
        let about = self.design.board.footprints[p].value().to_owned();
        let part = div()
            .flex()
            .gap(px(7.))
            .child(
                link(("load", p), name, &self.t)
                    .flex_none()
                    .on_click(cx.listener(move |this, _, _, cx| this.sim_part(p, cx))),
            )
            .child(div().min_w_0().truncate().text_color(self.t.ink3).child(about));
        cells(vec![
            (0., part.into_any_element()),
            (-62., value),
            (70., typed.into_any_element()),
        ])
        .h(px(26.))
        .into_any_element()
    }

    /// How it was worked out, what was taken for granted and what was left out.
    fn sim_method(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let a = self.simulation.answer(self.sim)?;
        let r = &a.results;
        let error = match self.sim {
            Sim::Heat => r.heat.as_ref()?.error,
            _ => r.power.as_ref()?.error,
        };
        let time = if r.seconds < 1. {
            format!("{:.0} ms", r.seconds * 1e3)
        } else {
            format!("{:.1} s", r.seconds)
        };
        let mut body = vec![pairs(
            &self.t,
            vec![
                row("Squares", r.squares.to_string()),
                row("Time", time),
                row("Error", format!("About {}% from the squares", figure_of(error * 100.))),
            ],
        )];
        let words = r.assumptions.iter().chain(&r.left_out);
        body.extend(words.map(|w| {
            div()
                .mt(px(6.))
                .text_color(self.t.ink2)
                .child(text(w.clone()))
                .into_any_element()
        }));
        let note = self.simulation.step.map_or("", |_| "Improving…");
        Some(self.section("Method", note, body, window, cx))
    }
}

/// Three figures that count, without needless noughts.
fn figure_of(v: f64) -> String {
    let places = match v.abs() {
        a if a >= 100. => 0,
        a if a >= 10. => 1,
        a if a >= 1. || a == 0. => 2,
        _ => 3,
    };
    format!("{v:.places$}")
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, VisualTestContext};

    use super::*;
    use crate::{example, workspace::open};

    fn corpus(at: &str) -> std::path::PathBuf {
        let home = std::env::var("ECAD_CORPUS")
            .unwrap_or_else(|_| format!("{}/.cache/ecad-corpus", std::env::var("HOME").unwrap_or_default()));
        Path::new(&home).join(at)
    }

    /// Answers the question that was asked, if there is one.
    fn solve(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
        view.update(cx, |w, cx| {
            let (setup, study) = w.simulation.question.clone().unwrap();
            let mut solver = ecad_sim::Solver::new(&w.design.board);
            let made = solver.solve(&setup, study, &Aim::default(), &ecad_sim::Control::default(), |_| ());
            let news = made.map_or_else(News::Failed, News::Answer);
            w.sim_news(w.simulation.asked, news, cx);
        });
        cx.run_until_parked();
    }

    #[test]
    fn numbers_keep_three_figures() {
        for (v, wanted) in [
            (0., "0.00"),
            (0.04, "0.040"),
            (4.347, "4.35"),
            (43.47, "43.5"),
            (434.7, "435"),
        ] {
            assert_eq!(figure_of(v), wanted);
        }
        assert_eq!(millivolts(0.0043), "4.30 mV");
        assert_eq!(millivolts(0.043), "43.0 mV");
        assert_eq!(millivolts(-1.5), "-1.50 V");
    }

    #[gpui::test]
    #[ignore = "needs the corpus"]
    fn a_real_board_is_solved_and_its_setup_kept(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("ecad-sim-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let from = corpus("kicad/demos/royalblue54L_feather");
        // The sheets are in folders of their own.
        assert!(
            std::process::Command::new("cp")
                .arg("-R")
                .arg(&from)
                .arg(&dir)
                .status()
                .unwrap()
                .success()
        );
        let project = dir.join("royalblue54L_feather/RoyalBlue54L-Feather.kicad_pro");
        let d = crate::design::open_design(&project).unwrap();
        let (view, cx) = open(d, cx);
        view.update(cx, |w, cx| {
            w.simulate(Sim::Drop, cx);
            let part = |n: &str| w.design.facts.part_of[n];
            let vdd = w.design.board.net("VDD").unwrap();
            let r = w.simulation.rails.iter().find(|r| r.net == vdd).unwrap();
            // The regulator's coil feeds the net through a jumper.
            assert_eq!(r.source, Some(part("JP1")));
            assert_eq!(r.volts, None);
            let mut loads: Vec<_> = r.loads.iter().map(|p| w.sim_reference(*p)).collect();
            loads.sort();
            assert_eq!(loads, ["U1", "U2", "U4", "U6"]);
            assert!(w.simulation.study(Sim::Drop).is_none());
            let u1 = part("U1");
            w.sim_typed(Figure::Volts(vdd), "3.3", cx);
            w.sim_typed(Figure::Takes(vdd, u1), "300m", cx);
            // The file has a stand-in for the size of its vias.
            w.sim_typed(Figure::Hole, "0.2", cx);
            let s = &w.simulation.setup;
            let back = |p: &Option<ecad_sim::Pins>| p.as_ref().map(|p| (p.part.clone(), p.net.clone()));
            assert_eq!(back(&s.sources[0].to), Some(("U2".into(), "GND".into())));
            assert_eq!(back(&s.loads[0].to), Some(("U1".into(), "GND".into())));
        });
        solve(&view, cx);
        let setup = view.update(cx, |w, cx| {
            assert_eq!(w.simulation.problems, vec![]);
            let (lost, part, volts) = w.simulation.worst("VDD").unwrap();
            assert_eq!(part, "U1");
            assert!(
                (volts - 3.3).abs() < 1e-6 && lost > 0.0005 && lost < 0.1,
                "{lost} {volts}"
            );
            assert!(w.simulation.shown.is_some());
            let scale = w.simulation.shown.as_ref().unwrap().scale;
            // One way is only part of what is lost there and back.
            assert!(scale.top > 0. && scale.top < lost, "{scale:?} {lost}");
            w.simulate(Sim::Heat, cx);
            w.simulation.setup.clone()
        });
        solve(&view, cx);
        view.update(cx, |w, _| {
            let heat = w.simulation.heat.as_ref().unwrap().results.heat.clone().unwrap();
            assert!(heat.from_copper > 0. && heat.hottest[0].celsius > setup.air.ambient_c);
            w.save_setup().unwrap();
        });
        assert_eq!(crate::design::open_design(&project).unwrap().setup, setup);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[gpui::test]
    fn the_example_is_solved_again_when_a_figure_changes(cx: &mut TestAppContext) {
        let (view, cx) = open(example::design(), cx);
        let vdd = view.update(cx, |w, cx| {
            let vdd = w.design.board.net("VDD").unwrap();
            w.simulate(Sim::Drop, cx);
            w.sim_net(vdd, cx);
            vdd
        });
        solve(&view, cx);
        let load = |w: &Workspace| w.design.facts.part_of["U1"];
        let first = view.update(cx, |w, cx| {
            assert_eq!(w.simulation.problems, vec![]);
            assert!(w.simulation.shown.is_some() && w.simulation.question.is_none());
            let power = w.simulation.power.as_ref().unwrap().results.power.clone().unwrap();
            // Each net has its own busiest places, even if every one of them is busier on another.
            for net in ["VDD", "USB.VBUS", "GND"] {
                let net = w.design.board.net(net);
                assert!(power.worst.iter().any(|p| Some(p.net) == net));
            }
            let lost = w.simulation.worst("VDD").unwrap();
            // Something that is no figure changes nothing, and is not asked.
            let u1 = load(w);
            w.sim_typed(Figure::Takes(vdd, u1), "lots", cx);
            assert!(w.simulation.question.is_none());
            // Five times the current loses five times the voltage. All of it, as both supplies share the ground.
            for l in w.simulation.setup.loads.clone() {
                let ecad_sim::Demand::Amps(a) = l.draws else { panic!() };
                let (net, part) = (
                    w.design.board.net(&l.from.net).unwrap(),
                    w.design.facts.part_of[&*l.from.part],
                );
                w.sim_typed(Figure::Takes(net, part), &(a * 5.).to_string(), cx);
            }
            lost
        });
        // An answer to a question that has been replaced since is not shown.
        let old = view.update(cx, |w, cx| {
            w.sim_news(w.simulation.asked - 1, News::Failed(Failure::NotSolved), cx);
            w.simulation.problems.is_empty()
        });
        assert!(old);
        solve(&view, cx);
        view.update(cx, |w, cx| {
            let (lost, part, _) = w.simulation.worst("VDD").unwrap();
            assert_eq!(part, first.1);
            assert!((lost / first.0 - 5.).abs() < 0.01, "{lost} {}", first.0);
            // Without any figures there is nothing to solve, and nothing to look at.
            let u1 = load(w);
            assert!(w.simulation.rail().unwrap().loads.contains(&u1));
            w.simulation.setup.loads.truncate(1);
            let last = w.simulation.setup.loads[0].from.part.clone();
            let last = w.design.facts.part_of[&*last];
            w.sim_typed(Figure::Takes(vdd, last), "", cx);
            assert!(w.simulation.study(Sim::Drop).is_none() && w.simulation.question.is_none());
            w.set_view(View::Board, cx);
            assert!(w.simulation.shown.is_none());
        });
    }

    #[gpui::test]
    fn a_figure_typed_in_the_panel_reaches_the_solver(cx: &mut TestAppContext) {
        let (view, cx) = open(example::design(), cx);
        cx.simulate_resize(size(px(1480.), px(1200.)));
        let what = view.update(cx, |w, cx| {
            w.simulate(Sim::Drop, cx);
            let vdd = w.design.board.net("VDD").unwrap();
            w.sim_net(vdd, cx);
            Figure::Takes(vdd, w.design.facts.part_of["U2"])
        });
        cx.run_until_parked();
        let draws = |w: &Workspace| {
            let mut l = w.simulation.setup.loads.iter().filter(|l| l.from.net == "VDD");
            l.find(|l| l.from.part == "U2").map(|l| l.draws)
        };
        assert_eq!(view.read_with(cx, |w, _| draws(w)), None);
        view.update_in(cx, |w, window, cx| {
            let field = w.simulation.fields[&what].0.clone();
            field.update(cx, |f, cx| f.focus(window, cx));
        });
        cx.simulate_input("25m");
        view.update(cx, |w, _| {
            assert_eq!(draws(w), Some(ecad_sim::Demand::Amps(0.025)));
            assert_eq!(w.simulation.question.as_ref().unwrap().0, w.simulation.setup);
            assert!(!w.simulation.fields[&what].1);
        });
        // Half a word is marked as wrong, and the last good figure stays.
        cx.simulate_input("x");
        view.update(cx, |w, _| {
            assert_eq!(draws(w), Some(ecad_sim::Demand::Amps(0.025)));
            assert!(w.simulation.fields[&what].1);
        });
    }

    #[gpui::test]
    fn the_board_answers_the_pointer(cx: &mut TestAppContext) {
        let (view, cx) = open(example::design(), cx);
        let vdd = view.update(cx, |w, cx| {
            w.simulate(Sim::Drop, cx);
            let vdd = w.design.board.net("VDD").unwrap();
            w.sim_net(vdd, cx);
            vdd
        });
        solve(&view, cx);
        view.update(cx, |w, cx| {
            let place = |w: &Workspace, name: &str, net: &str| {
                let f = &w.design.board.footprints[w.design.facts.part_of[name]];
                let net = w.design.board.net(net).unwrap();
                let pad = f.pads.iter().find(|p| p.net == net).unwrap();
                Point::new(f.place.at.x + pad.at.x, f.place.at.y + pad.at.y)
            };
            let top = w.design.copper_at(LayerId(0)).unwrap();
            w.set_layer(top, cx);
            // The voltage at a pin of the last part, which the setup says loses the most.
            w.pointer = Some((On::Board, place(w, "J5", "VDD")));
            let said: f64 = w.sim_note().unwrap().name.trim_end_matches(" V").parse().unwrap();
            let lost = w.simulation.worst("VDD").unwrap().0;
            assert!((3.3 - said - lost).abs() < 2e-4, "{said} {lost}");
            // The board itself, beside the copper of this net.
            w.pointer = Some((On::Board, Point::mm(-5., -5.)));
            assert!(w.sim_note().is_none());
            // A part that is on the net joins its loads once, one that is not only says so.
            let c1 = w.design.facts.part_of["C1"];
            let at = place(w, "C1", "VDD");
            w.sim_click(w.thing_at(at, cx), cx);
            w.sim_click(w.thing_at(at, cx), cx);
            let loads = |w: &Workspace| w.simulation.rails.iter().find(|r| r.net == vdd).unwrap().loads.clone();
            assert_eq!(loads(w).iter().filter(|p| **p == c1).count(), 1);
            let (before, at) = (loads(w).len(), place(w, "J3", "GND"));
            w.sim_click(w.thing_at(at, cx), cx);
            assert_eq!(loads(w).len(), before);
            w.simulate(Sim::Heat, cx);
            w.sim_click(w.thing_at(at, cx), cx);
            assert_eq!(w.sim_warm()[0], w.design.facts.part_of["J3"]);
        });
    }

    #[gpui::test]
    fn a_long_list_shows_its_start_and_what_matters(cx: &mut TestAppContext) {
        let (view, cx) = open(example::design(), cx);
        view.update(cx, |w, cx| {
            let (few, more) = w.sim_few("rails", (0..20).collect(), |i| i == 15, cx);
            assert_eq!(few, [0, 1, 2, 3, 4, 5, 6, 7, 15]);
            assert!(more.is_some());
            w.simulation.all.insert("rails");
            let (all, fewer) = w.sim_few("rails", (0..20).collect(), |_| false, cx);
            assert_eq!((all.len(), fewer.is_some()), (20, true));
            let (short, none) = w.sim_few("warm", vec![1, 2], |_: i32| false, cx);
            assert_eq!((short.len(), none.is_some()), (2, false));
        });
    }
}
