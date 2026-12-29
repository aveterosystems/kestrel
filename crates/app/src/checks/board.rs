//! Checking a board, and comparing it with its schematic and its libraries.

use std::sync::{Arc, Mutex};

use ecad_check::{
    Mark, accepted,
    drc::{self, Checked, Progress},
    parity::{Change, Difference, Match, compare},
};
use ecad_kicad::FootprintFiles;
use ecad_model::{Board, CheckSettings, DesignSettings, NetId, Nm, Severity, Whose};
use ecad_rules::{Item, ItemId, Reason, Rules};

use super::{
    finding::{Amount, Finding, Findings, Kind, Place, Wanted},
    libraries, names,
    standing::capital,
};
use crate::{board_setup::SetupPage, checks::strokes_of, design::Design};

/// What came of checking a board. Both are missing when it was stopped before there was anything.
pub(super) struct Outcome {
    /// Kept whole, so that after an edit only what is near it is checked again.
    pub checked: Option<Checked>,
    /// The findings, and what could not be checked. `None` when it was stopped.
    pub found: Option<(Findings, Vec<String>)>,
}

/// Checks the whole board, or what has changed since `last`. `files` are the footprints of libraries that are
/// read already.
pub(super) fn check(
    design: &Design,
    settings: &DesignSettings,
    last: Option<Checked>,
    files: &Mutex<FootprintFiles>,
    progress: &Progress,
) -> Outcome {
    let checks = design.check_settings();
    // Kinds that were off were never looked for, nor the files that some of them need.
    let is_as_strict = |last: &Checked| last.rules().check_settings().severities == checks.severities;
    let (checked, is_done) = match last.filter(is_as_strict) {
        Some(mut checked) => {
            let is_done = checked.update(&design.board, progress);
            (Some(checked), is_done)
        }
        None => {
            let mut settings = settings.clone();
            settings.library_footprints = libraries::read(design, files, progress);
            let checked = Checked::new(Rules::new(&design.board, &settings, strokes_of), progress);
            let is_done = checked.is_some();
            (checked, is_done)
        }
    };
    let found = checked.as_ref().filter(|_| is_done).map(|checked| {
        let mut all: Vec<Finding> = checked
            .findings()
            .iter()
            .map(|f| from_engine(f, design, checked.rules()))
            .collect();
        if !design.schematic.instances.is_empty() {
            let differences = compare(&design.schematic, &design.nets, &design.board, Match::References);
            all.extend(from_differences(&differences, design, &checks));
        }
        let mut missed = unread_rules(checked.rules());
        missed.extend(libraries::unread(design, checked.rules().settings()));
        missed.extend(not_built(checked.rules()));
        missed.extend(unmet(checked.rules()));
        missed.extend(empty_areas(&design.board));
        (Findings::new(all), missed)
    });
    Outcome { checked, found }
}

/// Errors and warnings on the board of a design that is not the one on show. `None` without a board, or without
/// settings to check it by. This can take seconds.
pub(crate) fn count_on_board(design: &Design) -> Option<(usize, usize)> {
    let settings = design.demands.board.as_ref().ok().filter(|_| design.has_board)?;
    let (found, _) = check(design, settings, None, &Mutex::default(), &Progress::default()).found?;
    Some((found.errors, found.warnings))
}

/// Says so when the project's own rules did not count.
fn unread_rules(rules: &Rules) -> Vec<String> {
    let line = |p: &ecad_rules::Problem| format!("Custom rules, line {}: {}", p.line, p.text);
    let mut out: Vec<String> = rules.problems().iter().map(line).collect();
    if !out.is_empty() {
        out.insert(
            0,
            "Custom rules weren't checked because the rule file has errors.".to_owned(),
        );
    }
    out
}

/// Names the checks that the project asks for and this program does not have.
fn not_built(rules: &Rules) -> Option<String> {
    let titles: Vec<&str> = drc::left_out(rules).iter().map(|kind| kind.title()).collect();
    (!titles.is_empty()).then(|| format!("Not checked yet: {}.", titles.join("; ").to_lowercase()))
}

/// Names the project's own rules that ask about something this board does not have.
fn unmet(rules: &Rules) -> Vec<String> {
    let mut out = Vec::new();
    let names = rules.unknown_names();
    if !names.is_empty() {
        let names: Vec<String> = names.iter().map(|(rule, name)| format!("{rule} ({name})")).collect();
        let names = names.join(", ");
        out.push(format!("Rules that refer to things not on this board: {names}."));
    }
    let nets = rules.nets_without_a_way();
    if !nets.is_empty() {
        let name = |net: &NetId| {
            rules
                .board()
                .nets
                .get(net.0 as usize)
                .map_or("", |n| &n.name)
                .to_owned()
        };
        let nets: Vec<String> = nets
            .iter()
            .map(|(rule, net)| format!("{} ({rule})", name(net)))
            .collect();
        let nets = nets.join(", ");
        out.push(format!("Not checked, no single path between the ends: {nets}."));
    }
    out
}

fn empty_areas(board: &Board) -> Option<String> {
    Some(match drc::empty_areas(board) {
        0 => return None,
        1 => "1 copper area isn't filled on every layer. Unfilled layers weren't checked.".to_owned(),
        count => {
            format!("{count} copper areas aren't filled on every layer. Unfilled layers weren't checked.")
        }
    })
}

fn from_engine(found: &drc::Finding, design: &Design, rules: &Rules) -> Finding {
    let title = found.kind.title();
    let amount = |value: Nm| match found.kind {
        drc::Kind::TrackAngle => Amount::Degrees(value),
        drc::Kind::StarvedThermal | drc::Kind::ViaCount | drc::Kind::StackedMicrovias => Amount::Count(value),
        drc::Kind::Crosstalk => Amount::Share(value),
        drc::Kind::AspectRatio => Amount::Ratio(value),
        _ if found.in_time => Amount::Time(value),
        _ => Amount::Length(value),
    };
    let rule = rules.explain(found.reason);
    // Things that may not even touch need no figures.
    let has_figures = found.wanted != Some(drc::Limit::AtLeast(0));
    Finding {
        kind: Kind::Board(found.kind),
        severity: found.severity,
        on_sheet: None,
        accepted: found
            .accepted
            .and_then(|at| rules.check_settings().exclusions.get(at).cloned()),
        text: found
            .note
            .as_deref()
            .map_or(title.to_owned(), |note| format!("{title}: {note}")),
        between: names::on_board(design, &found.items),
        nets: nets_of(design, &found.items),
        items: found.items.clone(),
        symbols: vec![],
        place: Place::Board {
            at: found.at,
            layer: found.layer,
        },
        found: found_amount(found.kind, found.found, found.wanted, amount).filter(|_| has_figures),
        wanted: found
            .wanted
            .filter(|_| has_figures)
            .map(|limit| Wanted::new(limit, amount)),
        rule: match found.kind {
            drc::Kind::ViaSpan => Some(("Layer stack".into(), Some(SetupPage::Stack))),
            drc::Kind::ReferenceGap | drc::Kind::ReferenceChange | drc::Kind::Crosstalk => {
                Some(("Signal checks".into(), Some(SetupPage::Signals)))
            }
            drc::Kind::UntestedNet | drc::Kind::TestPointSpacing | drc::Kind::TestPointNearPart => {
                Some(("Test points".into(), Some(SetupPage::Testing)))
            }
            drc::Kind::ViaInPad | drc::Kind::StackedMicrovias | drc::Kind::AspectRatio => {
                Some(("Via rules".into(), Some(SetupPage::Stack)))
            }
            _ => (found.reason != Reason::Nothing).then(|| (capital(&rule), page_of(found.reason))),
        },
    }
}

/// What was found, or how far was looked when nothing was, so that the figure is never left blank for a reason.
pub(super) fn found_amount(
    kind: drc::Kind,
    found: Option<Nm>,
    wanted: Option<drc::Limit>,
    amount: impl Fn(Nm) -> Amount,
) -> Option<Amount> {
    match (found, kind, wanted) {
        (Some(value), _, _) => Some(amount(value)),
        (None, drc::Kind::ReferenceChange, Some(drc::Limit::AtMost(distance))) => {
            Some(Amount::NoneWithin(distance * drc::RETURN_LOOK))
        }
        _ => None,
    }
}

/// Where the board setup shows what somebody asks for. The project's own rules have no page there.
fn page_of(reason: Reason) -> Option<SetupPage> {
    match reason {
        Reason::Rule(_) => None,
        Reason::Board => Some(SetupPage::Limits),
        Reason::Keepout(_) => Some(SetupPage::Areas),
        _ => Some(SetupPage::Classes),
    }
}

/// Those that the project wants to hear of, with those it accepts marked.
fn from_differences(all: &[Difference], design: &Design, checks: &CheckSettings) -> Vec<Finding> {
    let mut found: Vec<(Finding, Vec<Whose>)> = all
        .iter()
        .filter_map(|d| Some((from_difference(d, design, checks)?, things_of(d, design))))
        .collect();
    // What is only on the schematic cannot be told from the board's file.
    let known = found.iter_mut().filter(|(_, things)| !things.is_empty());
    let (mut findings, marks): (Vec<&mut Finding>, Vec<Mark>) = known
        .filter_map(|(finding, things)| {
            let (Kind::Board(kind), Place::Board { at, .. }) = (finding.kind, finding.place) else {
                return None;
            };
            let items = things.clone();
            let kind = kind.key();
            Some((
                finding,
                Mark {
                    kind,
                    at,
                    items,
                    told: "",
                },
            ))
        })
        .unzip();
    let covered = accepted(&checks.exclusions, &marks);
    for (finding, covered) in findings.iter_mut().zip(covered) {
        if let Some(exclusion) = covered {
            finding.severity = Severity::Excluded;
            finding.accepted = Some(checks.exclusions[exclusion].clone());
        }
    }
    found.into_iter().map(|(finding, _)| finding).collect()
}

/// The things on the board that a difference is about, in order.
fn things_of(found: &Difference, design: &Design) -> Vec<Whose> {
    let item = found.footprint.map(|f| item_of(f as u32, &found.change));
    let mut things: Vec<Whose> = item
        .and_then(|id| Some(id.find(&design.board)?.whose()))
        .into_iter()
        .collect();
    if let Change::RemoveRepeated(other) = found.change {
        let other = design.board.footprints.get(other);
        things.extend(other.map(|f| Whose {
            src: f.src,
            ..Whose::default()
        }));
    }
    things.sort();
    things
}

/// `None` for what the project does not want to hear of.
fn from_difference(found: &Difference, design: &Design, checks: &CheckSettings) -> Option<Finding> {
    let key = found.change.key()?;
    let kind = *drc::Kind::ALL.iter().find(|kind| kind.key() == key)?;
    let severity = kind.severity_in(checks);
    let items: Vec<ItemId> = found
        .footprint
        .map(|f| item_of(f as u32, &found.change))
        .into_iter()
        .collect();
    let place = place_of(found, design)?;
    (severity != Severity::Ignore).then(|| Finding {
        kind: Kind::Board(kind),
        severity,
        accepted: None,
        on_sheet: None,
        text: found.text.clone(),
        between: match &items[..] {
            [] => vec![found.reference.clone()],
            _ => names::on_board(design, &items),
        },
        nets: nets_of(design, &items),
        items,
        symbols: found.symbols.clone(),
        place,
        found: None,
        wanted: None,
        rule: None,
    })
}

fn item_of(footprint: u32, change: &Change) -> ItemId {
    match change {
        Change::MoveToNet { pad, .. } => ItemId::Pad(footprint, *pad as u32),
        _ => ItemId::Footprint(footprint),
    }
}

/// On the board if there is anything of it there, else on the sheet.
fn place_of(found: &Difference, design: &Design) -> Option<Place> {
    if let Some(footprint) = found.footprint.and_then(|f| design.board.footprints.get(f)) {
        let at = match &found.change {
            Change::MoveToNet { pad, .. } => footprint.place.apply(footprint.pads.get(*pad)?.at),
            _ => footprint.place.at,
        };
        return Some(Place::Board { at, layer: None });
    }
    let &spot = found.symbols.first()?;
    let at = ecad_check::erc::place(&design.schematic, spot)?;
    Some(Place::Sheet {
        sheet: spot.0 as usize,
        at,
    })
}

fn nets_of(design: &Design, items: &[ItemId]) -> Vec<NetId> {
    let found = items.iter().filter_map(|id| id.find(&design.board));
    let mut nets: Vec<NetId> = found.filter_map(|item: Item| item.net(&design.board)).collect();
    nets.retain(|net| *net != NetId::NONE);
    nets.sort();
    nets.dedup();
    nets
}

/// Whether two boards are the same for whoever lays them out, for whom what the layout needs counts as well.
pub(crate) fn is_same_layout(a: &Board, b: &Board) -> bool {
    is_same(a, b) && a.layout_needs == b.layout_needs && a.loads == b.loads
}

/// Whether two boards are one and the same to the checks. Lists that nobody changed are shared, so this costs nothing.
pub(crate) fn is_same(a: &Board, b: &Board) -> bool {
    Arc::ptr_eq(&a.tracks, &b.tracks)
        && Arc::ptr_eq(&a.vias, &b.vias)
        && Arc::ptr_eq(&a.zones, &b.zones)
        && Arc::ptr_eq(&a.footprints, &b.footprints)
        && Arc::ptr_eq(&a.shapes, &b.shapes)
        && Arc::ptr_eq(&a.texts, &b.texts)
        && Arc::ptr_eq(&a.nets, &b.nets)
        && Arc::ptr_eq(&a.classes, &b.classes)
        && Arc::ptr_eq(&a.limits, &b.limits)
        && Arc::ptr_eq(&a.layers, &b.layers)
        && Arc::ptr_eq(&a.stackup, &b.stackup)
        && Arc::ptr_eq(&a.spans, &b.spans)
        && Arc::ptr_eq(&a.signal_checks, &b.signal_checks)
        && Arc::ptr_eq(&a.test_points, &b.test_points)
}
