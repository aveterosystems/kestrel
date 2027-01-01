//! `run_checks`: what is wrong with the board or the schematic.

use ecad_actions::{finish::unfinished, kept_clear::kept_clear};
use ecad_assist::{StepWords, Tool};
use ecad_model::Severity;
use ecad_rules::ItemId;
use ecad_text::plain;
use serde_json::{Value, json};

use super::{Answer, Known, given, writing::counted};
use crate::{
    checks::{Finding, Findings, Kind, Place, Set},
    settings::Unit,
};

/// How many are listed at a time.
const MOST: usize = 40;

pub(super) fn tool() -> Tool {
    Tool {
        name: "run_checks",
        about: "Checks the board (DRC, with differences from the schematic) or the schematic (ERC). Alone it counts \
                the errors of each kind. With a kind, a part or a net it lists them, with what was measured, what is \
                asked for and by which rule.",
        takes: json!({
            "of": { "enum": ["board", "schematic"] },
            "kind": { "type": "string", "description": "Such as “clearance”, or “error” or “warning”." },
            "about": { "type": "string", "description": "Only those about this part or net." },
            "skip": { "type": "integer", "description": "Leaves out this many of the list." },
        }),
        needs: &["of"],
        changes: false,
        words: StepWords {
            running: "Checking",
            done: "Checked",
            failed: "Couldn't check",
            what: in_words,
        },
    }
}

pub(super) fn answer(known: &Known, given: &Value) -> Result<Answer, String> {
    let of = set(given);
    let (found, missed) = known.checked(of)?;
    let kind = given::names(given, "kind").pop().map(|kind| kind.to_lowercase());
    let about = given::names(given, "about").pop();
    if kind.is_none() && about.is_none() {
        let missed: Vec<String> = missed.iter().cloned().chain(no_return_paths(known, of)).collect();
        return Ok(Answer {
            text: summary(found, &missed) + &clear_areas(known, given) + &unfinished_looks(known, of),
            figure: figure(found.errors, found.warnings),
            ..Answer::default()
        });
    }
    let about = about.map(|name| About::read(known, &name)).transpose()?;
    let open = found.all.iter().filter(|f| !f.is_accepted());
    let listed: Vec<&Finding> = open
        .filter(|f| kind.as_ref().is_none_or(|kind| is_of(f, kind)))
        .filter(|f| about.as_ref().is_none_or(|about| about.is_in(f)))
        .collect();
    let skip = given["skip"].as_u64().unwrap_or(0) as usize;
    Ok(Answer {
        figure: listed.len().to_string(),
        text: list(known, &listed, skip, found),
        ..Answer::default()
    })
}

/// Says that the checks of return paths are off, on a board with inner layers. A signal over a plane of another net than
/// before would go unseen otherwise, and nobody would know that.
fn no_return_paths(known: &Known, of: Set) -> Option<String> {
    const OFF: &str = "return paths, such as signals that change between a ground and a power plane. The user can switch \
                       that on in Board setup, Signal checks";
    let board = &known.design.board;
    let checks = &board.signal_checks;
    let is_on = checks.is_on() && checks.gaps && checks.changes;
    (of == Set::Board && board.copper().count() > 2 && !is_on).then(|| OFF.to_owned())
}

fn is_of(finding: &Finding, kind: &str) -> bool {
    kind.trim_end_matches('s') == severity(finding.severity) || finding.kind.title().to_lowercase().contains(kind)
}

fn severity(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        _ => "warning",
    }
}

/// Which checks are asked for.
pub(super) fn set(given: &Value) -> Set {
    match given["of"].as_str() {
        Some("schematic") => Set::Schematic,
        _ => Set::Board,
    }
}

/// What the checks were asked about, in words.
fn in_words(given: &Value) -> String {
    let of = given["of"].as_str().unwrap_or("board");
    let one = |key: &str| given::names(given, key).pop();
    match (one("kind"), one("about")) {
        (None, None) => format!("the {of}"),
        (Some(kind), None) => format!("the {of}, {}", kind.to_lowercase()),
        (_, Some(about)) => format!("the {of}, {about}"),
    }
}

fn figure(errors: usize, warnings: usize) -> String {
    match errors {
        0 if warnings > 0 => counted(warnings, "warning"),
        _ => counted(errors, "error"),
    }
}

fn summary(found: &Findings, missed: &[String]) -> String {
    let mut out = vec![format!(
        "{}, {}. The user has accepted {} more.",
        counted(found.errors, "error"),
        counted(found.warnings, "warning"),
        found.accepted
    )];
    out.extend(
        found
            .kinds
            .iter()
            .map(|k| format!("- {} ({}): {}", k.kind.title(), severity(k.severity), k.open)),
    );
    if !missed.is_empty() {
        out.push("What was not checked:".to_owned());
        out.extend(missed.iter().map(|words| format!("- {words}")));
    }
    out.join("\n")
}

/// The rule areas of the board, which a part may have brought, and what is in them all the same.
fn clear_areas(known: &Known, given: &Value) -> String {
    let board = &known.design.board;
    let areas = match set(given) {
        Set::Board => kept_clear(board),
        Set::Schematic => Vec::new(),
    };
    let lines = areas.iter().map(|area| format!("\n- {}", area.in_words(board)));
    match areas.is_empty() {
        true => String::new(),
        false => format!("\nAreas that have to stay clear:{}", lines.collect::<String>()),
    }
}

/// What no rule forbids and yet looks unfinished.
fn unfinished_looks(known: &Known, of: Set) -> String {
    let board = &known.design.board;
    let all = match of {
        Set::Board => unfinished(board, &known.design.schematic),
        Set::Schematic => Vec::new(),
    };
    let lines = all.iter().take(MOST).map(|one| format!("\n- {}", one.line(board)));
    match all.is_empty() {
        true => String::new(),
        false => format!(
            "\nLooks unfinished, though no rule forbids it:{}",
            lines.collect::<String>()
        ),
    }
}

fn list(known: &Known, all: &[&Finding], skip: usize, found: &Findings) -> String {
    if all.is_empty() {
        let kinds: Vec<&str> = found.kinds.iter().map(|k| k.kind.title()).collect();
        return format!(
            "None of that. The kinds found are: {}.",
            super::writing::listed(kinds, 40)
        );
    }
    let mut out = vec![format!("{} found:", all.len())];
    out.extend(all.iter().skip(skip).take(MOST).map(|f| line(known, f)));
    let left = all.len().saturating_sub(skip + MOST);
    if left > 0 {
        out.push(format!("{left} more, with skip {}.", skip + MOST));
    }
    out.join("\n")
}

fn line(known: &Known, finding: &Finding) -> String {
    let severity = if finding.severity == Severity::Error {
        "Error"
    } else {
        "Warning"
    };
    let mut out = format!("- {severity}: {}", plain(&finding.text));
    let between = plain(&finding.between_words());
    if !between.is_empty() {
        out += &format!(". Between {between}");
    }
    if let Some(part) = is_within(known, finding) {
        out += &format!(". Both are in the footprint of {part} itself, so moving or routing doesn't change it");
    }
    let [is, wanted] = finding.figures(Unit::Mm);
    if !is.is_empty() || !wanted.is_empty() {
        out += &format!(". Found {is}, asked for {wanted}");
    }
    if let Some((rule, _)) = &finding.rule {
        out += &format!(". Rule: {}", plain(rule));
    }
    out + &match finding.place {
        Place::Board { at: place, layer } => {
            let layer = layer.map_or(String::new(), |l| format!(" on {}", known.design.layer_name(l)));
            format!(". At {}{layer}", known.at(place))
        }
        Place::Sheet { sheet, .. } => format!(". On sheet {}", known.design.sheet_name(sheet)),
    }
}

/// The part whose own pads are too close to each other, which comes from its footprint in the library.
fn is_within(known: &Known, finding: &Finding) -> Option<String> {
    use ecad_check::drc::Kind as Drc;
    let is_distance = [Drc::Clearance, Drc::HoleClearance, Drc::HoleToHole]
        .map(Kind::Board)
        .contains(&finding.kind);
    let [ItemId::Pad(first, _), ItemId::Pad(second, _)] = finding.items[..] else {
        return None;
    };
    let footprint = known.design.board.footprints.get(first as usize)?;
    (is_distance && first == second).then(|| footprint.reference().to_owned())
}

/// A part or a net that findings are about.
enum About {
    Part(String),
    Nets(Vec<ecad_model::NetId>),
}

impl About {
    fn read(known: &Known, name: &str) -> Result<Self, String> {
        if known.part(name).is_ok() {
            return Ok(Self::Part(name.to_owned()));
        }
        let nets = known
            .nets(name)
            .map_err(|_| format!("There is no part or net {name}. Use find to look for it."))?;
        Ok(Self::Nets(nets))
    }

    fn is_in(&self, finding: &Finding) -> bool {
        match self {
            // What a finding is between begins with the name of the part.
            Self::Part(name) => {
                let is_it = |words: &String| words.split([' ', ',']).any(|word| word == name);
                finding.between.iter().any(is_it)
            }
            Self::Nets(nets) => finding.nets.iter().any(|net| nets.contains(net)),
        }
    }
}
