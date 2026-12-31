//! Parts whose simulation model can't be read, as KiCad reports them.
//!
//! As KiCad does, a part that only has no model isn't reported: most parts of most boards have
//! none. The circuit simulation says so before it runs.

use ecad_nets::Item;
use ecad_spice::{Netlist, Project};

use super::Kind;
use super::checker::Checker;

pub(super) fn check(c: &mut Checker, project: Option<&Project>) {
    let Some(project) = project.filter(|_| c.wants(Kind::SimulationModelIssue)) else {
        return;
    };
    let netlist = Netlist::read(c.schematic, c.nets, project);
    for problem in netlist.problems.into_iter().filter(|p| !p.stops) {
        let spot = (problem.instance, Item::Symbol(problem.symbol));
        c.report(Kind::SimulationModelIssue, vec![spot], problem.text);
    }
}
