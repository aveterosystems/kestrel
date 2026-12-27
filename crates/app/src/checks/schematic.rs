//! Checking a schematic, with the libraries its parts come from.

use ecad_check::erc;
use ecad_kicad::{KicadFolders, load_libraries};
use ecad_model::{CheckSettings, ErcSettings, Libraries, Library, NetId, Severity};

use super::{
    finding::{Finding, Findings, Kind, Place},
    names,
};
use crate::design::Design;

const NO_KICAD: &str = "KiCad isn't installed, so symbols and footprints weren't compared with their libraries.";

/// Reads the libraries the schematic uses, which can take seconds, and says what could not be compared with them.
pub(super) fn libraries(design: &Design) -> (Option<Libraries>, Vec<String>) {
    let Some(top) = &design.demands.top_sheet else {
        return (None, vec![]);
    };
    let Some(folders) = KicadFolders::installed() else {
        return (None, vec![NO_KICAD.to_owned()]);
    };
    let mut libraries = load_libraries(top, &design.schematic, &folders);
    design.made.add_libraries(&mut libraries);
    let symbols = libraries
        .symbols
        .iter()
        .filter(|l| matches!(l.1, Library::Unknown))
        .map(|l| l.0);
    let footprints = libraries
        .footprints
        .iter()
        .filter(|l| matches!(l.1, Library::Unknown))
        .map(|l| l.0);
    let unread = symbols.chain(footprints);
    let notes = unread.map(|name| format!("Couldn't read the library {name}. Items from it weren't compared."));
    let notes = notes.collect();
    (Some(libraries), notes)
}

/// Says so when the project asks for the one check that is not built.
pub(super) fn not_built(checks: &CheckSettings) -> Option<String> {
    let kind = erc::Kind::SimulationModelIssue;
    let severity = kind.severity_in(checks);
    (severity != Severity::Ignore).then(|| "Simulation models aren't checked yet.".to_owned())
}

pub(super) fn check(design: &Design, settings: &ErcSettings, libraries: Option<&Libraries>) -> Findings {
    let found = erc::check(&design.schematic, &design.nets, settings, libraries);
    Findings::new(found.into_iter().map(|f| from_engine(f, design)).collect())
}

fn from_engine(found: erc::Finding, design: &Design) -> Finding {
    let accepted = found
        .accepted
        .and_then(|at| design.schematic.check_settings.exclusions.get(at));
    Finding {
        kind: Kind::Schematic(found.kind),
        severity: found.severity,
        accepted: accepted.cloned(),
        on_sheet: Some(found.exclusion(&design.schematic)),
        between: names::on_sheets(design, &found.items),
        nets: nets_of(design, &found.items),
        text: found.text,
        items: vec![],
        place: Place::Sheet {
            sheet: found.instance as usize,
            at: found.at,
        },
        symbols: found.items,
        found: None,
        wanted: None,
        rule: None,
    }
}

/// The nets of the design by the names they have on the schematic.
fn nets_of(design: &Design, spots: &[erc::Spot]) -> Vec<NetId> {
    let on = spots
        .iter()
        .filter_map(|&(sheet, item)| design.nets.net(sheet as usize, item));
    let mut nets: Vec<NetId> = on
        .filter_map(|net| design.facts.net_of.get(net.0 as usize).copied())
        .collect();
    nets.retain(|net| *net != NetId::NONE);
    nets.sort();
    nets.dedup();
    nets
}
