//! The probe: a click on a wire or a label plots its voltage, and one on a pin the current into it. A second click takes
//! it out of the plot. It chooses signals as the list in the panel does, and says why something can't be plotted.
//!
//! What takes a click and what is lit under the pointer follow SCH_EDITOR_CONTROL::SimProbe in KiCad's
//! eeschema/tools/sch_editor_control.cpp.
//! Copyright (C) 2019-2023 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::sync::Arc;

use ecad_model::{Point, Schematic};
use ecad_nets::{Item, Nets, Page, pins, stacked};
use ecad_spice::{Netlist, Project};
use gpui::{App, Context, Task, Window};

use super::Way;
use crate::{
    background::in_background, checks::schematic::simulation_project, drawings::pointer::UnderPointer, layout::Panel,
    workspace::Workspace,
};

pub(super) const PROBE: &str = "probe";

/// What the probe knows of the schematic.
#[derive(Default)]
pub(super) struct Probe {
    read: Option<Read>,
    reading: Option<Task<()>>,
    /// What was clicked before the models were read, with the use of its sheet.
    waiting: Option<(usize, Item)>,
}

/// The netlist of a schematic, and which that was.
struct Read {
    schematic: Arc<Schematic>,
    nets: Arc<Nets>,
    netlist: Netlist,
}

/// What a click plots.
#[derive(Debug, PartialEq)]
struct Probed {
    signal: String,
    /// Which way a current is positive.
    about: String,
}

impl Workspace {
    pub(crate) fn probes(&self) -> bool {
        self.tool == PROBE
    }

    /// Takes the probe in hand, or puts it away, with the circuit and its schematic on show.
    pub(crate) fn switch_probe(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.probes() {
            return self.put_tool_away(cx);
        }
        self.change_layout(cx, |l| l.show(Panel::Simulation, true));
        self.show_circuit(true, cx);
        self.circuit_follows_project();
        self.take_tool(PROBE, window, cx);
        self.read_for_probe(cx);
    }

    /// The pointer moved with the probe in hand.
    pub(crate) fn probe_hovered(&mut self, at: Point, cx: &mut Context<Self>) -> Option<Item> {
        self.read_for_probe(cx);
        self.probe_thing(at, cx)
    }

    /// What the probe would take at a place: what is on a net first, as a wire may cross the body of a part.
    fn probe_thing(&self, at: Point, cx: &App) -> Option<Item> {
        let things = self.sheet_things(at, cx);
        let is_on_net = |item: &&Item| {
            matches!(
                item,
                Item::Pin(..)
                    | Item::Wire(_)
                    | Item::Label(_)
                    | Item::Junction(_)
                    | Item::BusEntry(_)
                    | Item::SheetPin(..)
            )
        };
        let is_part = |item: &&Item| matches!(item, Item::Symbol(_) | Item::Field(..));
        let mut found = things.iter().find(is_on_net).or(things.iter().find(is_part)).copied();
        if let Some(Item::Field(symbol, _)) = found {
            found = Some(Item::Symbol(symbol));
        }
        found
    }

    /// Reads the models again when the schematic is another one than they were read for.
    fn read_for_probe(&mut self, cx: &mut Context<Self>) {
        if self.probe_netlist().is_some() || self.circuit.probe.reading.is_some() || self.drafting.is_behind() {
            return;
        }
        let design = self.design.clone();
        let work = move || {
            let project = simulation_project(&design).unwrap_or_else(|| Project {
                folder: std::env::temp_dir(),
                shared_symbols: None,
            });
            let netlist = Netlist::read(&design.schematic, &design.nets, &project);
            Read {
                schematic: design.schematic.clone(),
                nets: design.nets.clone(),
                netlist,
            }
        };
        let read = in_background(work, cx);
        self.circuit.probe.reading = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                let probe = &mut this.circuit.probe;
                (probe.read, probe.reading) = (read, None);
                let waiting = probe.waiting.take();
                match waiting {
                    Some((sheet, item)) if this.probe_netlist().is_some() => this.probe_item(sheet, item, cx),
                    Some(_) => this.flash("Couldn't read the simulation models. Click again.", cx),
                    None => {}
                }
                cx.notify();
            });
        }));
    }

    fn probe_netlist(&self) -> Option<&Netlist> {
        let read = self.circuit.probe.read.as_ref()?;
        let design = &self.design;
        let is_now = Arc::ptr_eq(&read.schematic, &design.schematic) && Arc::ptr_eq(&read.nets, &design.nets);
        is_now.then_some(&read.netlist)
    }

    /// A click with the probe in hand. On the empty sheet it means nothing.
    pub(crate) fn probe_click(&mut self, at: Point, cx: &mut Context<Self>) {
        let Some(item) = self.probe_thing(at, cx) else { return };
        if self.probe_netlist().is_some() {
            return self.probe_item(self.sheet, item, cx);
        }
        self.circuit.probe.waiting = Some((self.sheet, item));
        self.read_for_probe(cx);
    }

    pub(super) fn probe_item(&mut self, sheet: usize, item: Item, cx: &mut Context<Self>) {
        let Some(probed) = self.probed(sheet, item) else { return };
        let signal = match probed {
            Ok(probed) => probed.signal,
            Err(why) => return self.flash(why, cx),
        };
        let at = self.circuit.chosen;
        let is_on = self.switch_signal(at, &signal, cx);
        let is_found = |ran: &Arc<super::Ran>| ran.signals.iter().any(|s| s.eq_ignore_ascii_case(&signal));
        if !self.ran_as_chosen().is_some_and(|ran| is_found(&ran)) {
            self.flash(
                match is_on {
                    true => format!("{signal} will be plotted on the next run."),
                    false => format!("{signal} won't be plotted."),
                },
                cx,
            );
        }
    }

    /// The signal of something on a sheet, or why it has none. `None` until the models are read.
    fn probed(&self, sheet: usize, item: Item) -> Option<Result<Probed, String>> {
        let netlist = self.probe_netlist()?;
        if let Some(why) = self.plots_no_signals() {
            return Some(Err(why.into()));
        }
        let found = self.signal_of(netlist, sheet, item);
        let gives_none = |signal: &str| {
            let ran = self.ran_as_chosen().filter(|ran| self.is_up_to_date(ran));
            ran.is_some_and(|ran| !ran.signals.iter().any(|s| s.eq_ignore_ascii_case(signal)))
        };
        Some(found.and_then(|probed| match gives_none(&probed.signal) {
            true => Err(format!("ngspice gave no {}.", probed.signal)),
            false => Ok(probed),
        }))
    }

    /// Why the analysis chosen has no plot of voltages and currents.
    pub(super) fn plots_no_signals(&self) -> Option<&'static str> {
        match self.circuit.chosen {
            0 if self.circuit.ways.chosen == Way::Once => {
                Some("An operating point has no plot. Its values are in the panel.")
            }
            4 => Some("Noise plots only noise densities. Choose another analysis."),
            _ => None,
        }
    }

    fn signal_of(&self, netlist: &Netlist, sheet: usize, item: Item) -> Result<Probed, String> {
        let (schematic, nets) = (&self.design.schematic, &self.design.nets);
        let page = Page::new(schematic, sheet).ok_or("That sheet is gone.")?;
        let on_net = |item| {
            let net = nets.net(sheet, item).ok_or("No simulated part is on this net.")?;
            if !nets.members(net).is_empty() {
                return Err("A bus has many nets. Click one of its wires.".to_owned());
            }
            Ok(Probed {
                signal: netlist.voltage_of(nets.name(net))?,
                about: String::new(),
            })
        };
        let (Item::Pin(symbol, _) | Item::Symbol(symbol)) = item else {
            return on_net(item);
        };
        let part = page.sheet().symbols.get(symbol as usize).ok_or("That part is gone.")?;
        let reference = page.reference(part);
        if reference.starts_with('#') {
            // A power symbol only names a net.
            return on_net(Item::Pin(symbol, 0));
        }
        let Item::Pin(_, place) = item else {
            return Err("Click a pin for its current, or a wire for its voltage.".into());
        };
        let pin = pins(page.sheet(), part, page.unit(part)).nth(place as usize);
        let number = &pin.ok_or("That pin is gone.")?.number;
        let number = stacked(number).map_or(number.to_string(), |all| all[0].clone());
        let current = netlist.current_into(reference, &number)?;
        Ok(Probed {
            signal: current.signal,
            about: format!("Positive into pin {} of {reference}", current.into),
        })
    }

    /// What a click would plot of what is under the pointer.
    pub(crate) fn probe_note(&self, item: Item) -> Option<UnderPointer> {
        Some(match self.probed(self.sheet, item)? {
            Ok(probed) => {
                let plotted = &self.circuit.plotted[self.circuit.chosen];
                let is_on = plotted.iter().any(|s| s.eq_ignore_ascii_case(&probed.signal));
                let click = if is_on {
                    "Click to remove it from the plot"
                } else {
                    "Click to plot"
                };
                let lines = [probed.about, click.to_owned()];
                UnderPointer {
                    name: probed.signal,
                    about: lines
                        .into_iter()
                        .filter(|l| !l.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n"),
                }
            }
            Err(why) => UnderPointer {
                name: why,
                about: String::new(),
            },
        })
    }
}
