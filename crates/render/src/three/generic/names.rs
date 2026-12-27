//! What a footprint's name or a model's file name says about its package. Two styles are read:
//! KiCad's, such as `SOIC-8_3.9x4.9mm_P1.27mm`, and EasyEDA's, such as `SOIC-8_L4.9-W3.9-H1.7-LS6.0-P1.27`,
//! and the IPC-7351 names some libraries use, such as `RESC1608X55N`.

use super::Family;

/// What one name says. Sizes are in millimetres.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Named {
    pub family: Option<Family>,
    /// The package as its standard names it, such as `SOT-23`, `TSSOP` or `0603`, to look up what the name leaves out.
    pub kind: String,
    pub leads: Option<usize>,
    pub pitch: Option<f64>,
    /// Along the rows of leads, or from end to end for a part with two.
    pub length: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub span: Option<f64>,
    pub diameter: Option<f64>,
    /// Rows and columns, of a header or a grid of balls.
    pub grid: Option<[usize; 2]>,
    /// A female header.
    pub female: bool,
    pub light: Option<&'static str>,
}

/// Reads one name, a footprint's or a model's path. `None` when it says nothing about the package.
pub(super) fn read(name: &str) -> Option<Named> {
    let stem = stem(name).to_uppercase();
    let mut named = family(&stem).unwrap_or_default();
    sizes(&stem, &mut named);
    named.light = ["RED", "GREEN", "BLUE", "YELLOW", "WHITE", "ORANGE", "AMBER"]
        .into_iter()
        .find(|c| stem.split(['_', '-']).any(|w| w == *c));
    (named.family.is_some() || named.length.or(named.diameter).is_some()).then_some(named)
}

/// The name without its library, folders and file ending.
pub(super) fn stem(name: &str) -> &str {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let name = name.rsplit_once(':').map_or(name, |(_, n)| n);
    let lower = name.to_ascii_lowercase();
    let ends = [".wrl", ".step", ".stp", ".wings", ".igs", ".iges"];
    match ends.iter().find(|e| lower.ends_with(*e)) {
        Some(end) => &name[..name.len() - end.len()],
        None => name,
    }
}

/// Starts of names that say what a part is, but are not a package's: `kinds` has these, and the drawing their sizes.
const DRAWN: &[&str] = &[
    "L_TOROID",
    "L_AXIAL",
    "L_RADIAL",
    "L_COMMONMODE",
    "L_MOUNT",
    "L_SELF",
    "L_NEOSID_AIR",
    "CRYSTAL_AT310",
    "CRYSTAL_C2",
    "CRYSTAL_C3",
    "CRYSTAL_DS",
    "OSCILLATOR_OCXO",
    "OSCILLATOR_SMD_OCXO",
    "CP_ELEC_CAP-XX",
];

/// The family from the first words of the name.
fn family(up: &str) -> Option<Named> {
    if DRAWN.iter().any(|start| up.starts_with(start)) {
        return None;
    }
    if let Some(named) = chip(up).or_else(|| ipc(up)) {
        return Some(named);
    }
    let mut words = up.split('_');
    let mut word = words.next()?;
    let second = words.next().unwrap_or("");
    if matches!(word, "D" | "DIODE") {
        word = second;
    }
    let parts: Vec<&str> = word.split('-').collect();
    let head = parts[0];
    let number = |i: usize| parts.get(i).and_then(|p| p.parse::<usize>().ok());
    let tokens: Vec<&str> = up.split(['_', '-']).collect();
    let (family, kind, leads) = match head {
        "SOD" => (Family::SodDiode, format!("SOD-{}", parts.get(1)?), Some(2)),
        // `SMA_Amphenol` is a coaxial connector, `SMA_L4.3-W2.6` and `SMA_Handsoldering` are diodes.
        "SMA" | "SMB" | "SMC" if !coaxial(up) => (Family::MouldedDiode, head.to_owned(), Some(2)),
        // What `ecad_make` calls parts whose sizes are all that is known.
        "MOULDED" => (Family::MouldedDiode, "SMA".into(), Some(2)),
        "CHIP" => (Family::ChipResistor, "CHIP".into(), Some(2)),
        "DO" if word.starts_with("DO-214") => (Family::MouldedDiode, word.to_owned(), Some(2)),
        "SOT" | "TSOT" | "SC" => {
            parts.get(1)?;
            (Family::Sot, word.to_owned(), number(2))
        }
        "SOIC" | "SO" | "SOP" => (Family::Soic, "SOIC".into(), number(1)),
        "SSOP" | "TSSOP" | "MSOP" | "QSOP" | "VSSOP" | "HTSSOP" | "TSOP" | "HVSSOP" => {
            (Family::Ssop, head.to_owned(), number(1))
        }
        "LQFP" | "TQFP" | "QFP" | "PQFP" | "VQFP" | "HTQFP" => (Family::Qfp, head.to_owned(), number(1)),
        // `WSON` and `HVSON`, but not a maker such as Degson.
        h if h.contains("QFN") || h.ends_with("DFN") || (h.ends_with("SON") && h.len() < 6) => {
            (Family::Qfn, h.to_owned(), number(1))
        }
        h if h.contains("BGA") => (Family::Bga, "BGA".into(), number(1)),
        "CRYSTAL" | "OSC" | "XTAL" | "OSCILLATOR" => (Family::Crystal, crystal_kind(&tokens), None),
        "IND" | "L" => (Family::PowerInductor, "IND".into(), Some(2)),
        "CP" | "CAP" if second.starts_with("ELEC") || second.starts_with("RADIAL") || up.contains("_BD") => {
            (Family::Electrolytic, "CP".into(), Some(2))
        }
        "PINHEADER" => (Family::PinHeader, head.into(), None),
        "PINSOCKET" => (Family::Socket, head.into(), None),
        "HDR" if tokens.contains(&"F") => (Family::Socket, head.into(), None),
        "HDR" => (Family::PinHeader, head.into(), None),
        "KEY" => (Family::TactileSwitch, head.into(), None),
        "SW" if second == "PUSH" || second.starts_with("TACT") => (Family::TactileSwitch, head.into(), None),
        "USB" if parts.get(1) == Some(&"C") || second == "C" => (Family::UsbC, "USB-C".into(), None),
        "TYPE" if parts.get(1) == Some(&"C") => (Family::UsbC, "USB-C".into(), None),
        "LED" if parts.get(1) == Some(&"TH") || second.starts_with('D') => {
            (Family::ThroughHoleLed, "LED".into(), Some(2))
        }
        _ => return None,
    };
    Some(Named {
        family: Some(family),
        kind,
        leads,
        ..Default::default()
    })
}

/// Whether a name that starts with `SMA` goes on with its maker, or says how the connector sits.
fn coaxial(up: &str) -> bool {
    let after = up
        .get(4..)
        .filter(|_| up.starts_with("SMA_") || up.starts_with("SMB_"))
        .unwrap_or("");
    let letters = after
        .get(..2)
        .is_some_and(|s| s.bytes().all(|b| b.is_ascii_alphabetic()));
    letters && !after.starts_with("HANDSOLDER")
}

/// Chip parts, named after their size code: `R0603`, `R_0603_1608Metric`, `LED0603-RD_RED`, `F1206`.
fn chip(up: &str) -> Option<Named> {
    let kinds = [
        ("LED", Family::ChipLed),
        ("FUSE", Family::ChipFuse),
        ("R", Family::ChipResistor),
        ("C", Family::ChipCapacitor),
        ("L", Family::ChipInductor),
        ("F", Family::ChipFuse),
    ];
    let (prefix, family) = kinds.into_iter().find(|(p, _)| up.starts_with(p))?;
    let rest = up[prefix.len()..].trim_start_matches('_');
    let code = rest.get(..4).filter(|c| c.bytes().all(|b| b.is_ascii_digit()))?;
    let after = rest[4..].chars().next();
    if !matches!(after, None | Some('_' | '-')) {
        return None;
    }
    Some(Named {
        family: Some(family),
        kind: code.to_owned(),
        leads: Some(2),
        ..Default::default()
    })
}

/// IPC-7351 names: `RESC1608X55N` is a chip resistor 1.6 by 0.8 and 0.55 high, `SOD3716X135N` a SOD diode 3.7 from
/// lead to lead, 1.6 wide and 1.35 high.
fn ipc(up: &str) -> Option<Named> {
    let kinds = [
        ("RESC", Family::ChipResistor),
        ("CAPC", Family::ChipCapacitor),
        ("INDC", Family::ChipInductor),
        ("LEDC", Family::ChipLed),
        ("FUSC", Family::ChipFuse),
        ("SOD", Family::SodDiode),
    ];
    let (prefix, family) = kinds.into_iter().find(|(p, _)| up.starts_with(p))?;
    let rest = &up[prefix.len()..];
    let (size, high) = rest.split_once('X')?;
    let digits = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse::<f64>().ok())
            .flatten()
    };
    let (long, wide) = (digits(size.get(..2)?)? / 10.0, digits(size.get(2..)?)? / 10.0);
    let high = high.trim_end_matches(char::is_alphabetic);
    let height = digits(high.get(..high.find(|c: char| !c.is_ascii_digit()).unwrap_or(high.len()))?)? / 100.0;
    let lead_to_lead = family == Family::SodDiode;
    Some(Named {
        family: Some(family),
        kind: prefix.to_owned(),
        leads: Some(2),
        // shortcut: the body of a SOD is taken as 70% of its span, until IPC names give it
        length: Some(if lead_to_lead { long * 0.7 } else { long }),
        width: Some(wide),
        height: Some(height),
        span: lead_to_lead.then_some(long),
        ..Default::default()
    })
}

/// A crystal's size code, such as `5032` in `Crystal_SMD_5032-2Pin_5.0x3.2mm`.
fn crystal_kind(tokens: &[&str]) -> String {
    let code = tokens
        .iter()
        .find(|t| t.len() == 4 && t.bytes().all(|b| b.is_ascii_digit()));
    code.map_or_else(|| "CRYSTAL".into(), |c| (*c).to_owned())
}

/// Sizes written in the name, in either style.
fn sizes(up: &str, named: &mut Named) {
    let rowed = !matches!(
        named.family,
        Some(
            Family::ChipResistor
                | Family::ChipCapacitor
                | Family::ChipInductor
                | Family::ChipFuse
                | Family::ChipLed
                | Family::PowerInductor
                | Family::SodDiode
                | Family::MouldedDiode
                | Family::Crystal
                | Family::Electrolytic
        )
    );
    for token in up.split(['_', '-', ' ']) {
        let token = token.strip_suffix("MM").unwrap_or(token);
        if let Some((a, b)) = token.split_once('X') {
            times(a, b, rowed, named);
            continue;
        }
        if let Some(n) = token.strip_suffix('P').and_then(|n| n.parse::<usize>().ok()) {
            named.leads = named.leads.or(Some(n));
            continue;
        }
        let split = token.find(|c: char| c.is_ascii_digit()).unwrap_or(token.len());
        let (letters, value) = token.split_at(split);
        let Some(value) = length(value) else { continue };
        let field = match letters {
            "L" => &mut named.length,
            "W" => &mut named.width,
            "H" => &mut named.height,
            "LS" => &mut named.span,
            "P" => &mut named.pitch,
            "D" | "BD" => &mut named.diameter,
            _ => continue,
        };
        *field = field.or(Some(value));
    }
}

/// `3.9x4.9` across and along the rows, `5.0x3.2` from end to end and across, `6.3x7.7` an electrolytic's diameter
/// and height, `1x04` the rows and columns of a header, `Layout9x9` a grid of balls.
fn times(a: &str, b: &str, rowed: bool, named: &mut Named) {
    let a = a.strip_prefix("LAYOUT").unwrap_or(a);
    if let (Ok(rows), Ok(columns)) = (a.parse::<usize>(), b.parse::<usize>())
        && matches!(named.family, Some(Family::PinHeader | Family::Socket | Family::Bga))
    {
        named.grid = named.grid.or(Some([rows, columns]));
        return;
    }
    let (Some(a), Some(b)) = (length(a), length(b)) else {
        return;
    };
    let (length, width) = match named.family {
        Some(Family::Electrolytic) => {
            named.diameter = named.diameter.or(Some(a));
            named.height = named.height.or(Some(b));
            return;
        }
        _ if rowed => (b, a),
        _ => (a, b),
    };
    named.length = named.length.or(Some(length));
    named.width = named.width.or(Some(width));
}

/// A length in millimetres, if the text is one that a package could have.
fn length(text: &str) -> Option<f64> {
    let starts = text.bytes().next().is_some_and(|b| b.is_ascii_digit());
    let value: f64 = text.parse().ok().filter(|_| starts)?;
    (value > 0.0 && value < 200.0).then_some(value)
}
