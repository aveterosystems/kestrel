//! Voltage and current sources: their parameters, and what they write after their pins.
//!
//! Ported from KiCad: eeschema/sim/sim_model_source.cpp.
//! Copyright (C) 2022 Mikolaj Wielgus
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use super::Param;
use crate::value::to_spice;

/// The parameters of a source of this `Sim.Type`, with their defaults, in KiCad's order. `voltage`
/// adds the port of an S-parameter analysis.
pub(crate) fn params(field: &str, voltage: bool) -> Vec<Param> {
    let own: &[(&str, &str)] = match field {
        "DC" => &[("dc", "0")],
        "SIN" => &[
            ("dc", ""),
            ("ampl", ""),
            ("f", "1/tstop"),
            ("td", "0"),
            ("theta", "0"),
            ("phase", "0"),
        ],
        "PULSE" => &[
            ("y1", ""),
            ("y2", ""),
            ("td", "0"),
            ("tr", "tstep"),
            ("tf", "tstep"),
            ("tw", "tstop"),
            ("per", "tstop"),
            ("np", ""),
        ],
        "EXP" => &[
            ("y1", ""),
            ("y2", ""),
            ("td1", "0"),
            ("tau1", "tstep"),
            ("td2", "td1+tstep"),
            ("tau2", "tstep"),
        ],
        "AM" => &[
            ("vo", ""),
            ("vmo", ""),
            ("vma", ""),
            ("fm", "5/tstop"),
            ("fc", "500/tstop"),
            ("td", "0"),
            ("phasem", "0"),
            ("phasec", "0"),
        ],
        "SFFM" => &[
            ("vo", ""),
            ("va", ""),
            ("fm", "5/tstop"),
            ("mdi", ""),
            ("fc", "500/tstop"),
            ("phasem", "0"),
            ("phasec", "0"),
        ],
        "PWL" => &[("pwl", "")],
        "WHITENOISE" => &[("rms", "0"), ("dt", "0")],
        "PINKNOISE" => &[("rms", "0"), ("slope", "1"), ("dt", "0")],
        "BURSTNOISE" => &[("ampl", "0"), ("tcapt", "0"), ("temit", "0")],
        "RANDUNIFORM" => &[("ts", ""), ("td", "0"), ("range", "1"), ("offset", "0")],
        "RANDGAUSSIAN" => &[("ts", ""), ("td", "0"), ("stddev", "1"), ("mean", "0")],
        "RANDEXP" => &[("ts", ""), ("td", "0"), ("mean", "1"), ("offset", "0")],
        "RANDPOISSON" => &[("ts", ""), ("td", "0"), ("lambda", "1"), ("offset", "0")],
        _ => &[],
    };
    let mut all: Vec<Param> = own.iter().map(|&(name, default)| Param::new(name, default)).collect();
    all.extend([Param::new("ac", "0"), Param::new("ph", "0")]);
    if voltage {
        all.extend([Param::new("portnum", ""), Param::new("z0", "")]);
    }
    all
}

/// The parameters of a controlled source: its gain, and for one controlled by a current, the
/// source whose current it is.
pub(crate) fn controlled_params(by_current: bool) -> Vec<Param> {
    let mut all = vec![Param::new("gain", "1")];
    if by_current {
        all.push(Param::new("control", ""));
    }
    all
}

/// Sets a parameter as KiCad does for sources: the ones before it that are empty get its default,
/// or `0` where that is no number.
pub(crate) fn set(params: &mut [Param], at: usize, value: &str) {
    if value.is_empty() {
        params[at].value.clear();
        return;
    }
    let default = &params[at].default;
    let fill = if default.parse::<f64>().is_ok() {
        default.clone()
    } else {
        "0".to_owned()
    };
    for earlier in &mut params[..at] {
        if earlier.value.is_empty() {
            earlier.value = fill.clone();
        }
    }
    params[at].value = value.to_owned();
}

/// What a source writes after its pins: `DC 5`, then its function, `AC 1 0` and its port.
pub(crate) fn line(field: &str, function: &str, params: &[Param]) -> String {
    let value = |name: &str| {
        params
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
            .map(|p| to_spice(&p.value))
    };
    let or = |name: &str, usual: &str| {
        value(name)
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| usual.to_owned())
    };
    let ac = value("ac").unwrap_or_default();
    let dc = value("dc").unwrap_or_default();
    let mut out = String::new();
    if !dc.is_empty() {
        out += &format!("DC {dc} ");
    }
    if !function.is_empty() && field != "DC" {
        let args = match field {
            "PWL" => pwl_values(params.first().map_or("", |p| &p.value)),
            "WHITENOISE" => format!("{} {} 0 0 0 0 0 ", or("rms", "0"), or("dt", "0")),
            "PINKNOISE" => format!("0 {} {} {} 0 0 0 ", or("dt", "0"), or("slope", "0"), or("rms", "0")),
            "BURSTNOISE" => format!("0 0 0 0 {} {} {} ", or("ampl", "0"), or("tcapt", "0"), or("temit", "0")),
            "RANDUNIFORM" => random(1, ["range", "offset"], ["1", "0"], &or),
            "RANDGAUSSIAN" => random(2, ["stddev", "mean"], ["1", "0"], &or),
            "RANDEXP" => random(3, ["mean", "offset"], ["1", "0"], &or),
            "RANDPOISSON" => random(4, ["lambda", "offset"], ["1", "0"], &or),
            _ => plain_args(field, params, !ac.is_empty()),
        };
        out += &format!("{function}( {args}) ");
    }
    if !ac.is_empty() {
        out += &format!("AC {ac} {} ", value("ph").unwrap_or_default());
    }
    let port = value("portnum").unwrap_or_default();
    if !port.is_empty() {
        out += &format!("portnum {port} ");
        let z0 = value("z0").unwrap_or_default();
        if !z0.is_empty() {
            out += &format!("z0 {z0} ");
        }
    }
    if out.is_empty() {
        out = params.first().map_or(String::new(), |p| to_spice(&p.value));
    }
    out
}

/// What a controlled source writes after its pins: its gain, after the source it follows.
pub(crate) fn controlled_line(by_current: bool, params: &[Param]) -> String {
    let or = |name: &str, usual: &str| {
        let found = params.iter().find(|p| p.name == name).map(|p| to_spice(&p.value));
        found.filter(|v| !v.is_empty()).unwrap_or_else(|| usual.to_owned())
    };
    if by_current {
        format!("{} {} ", or("control", "V?"), or("gain", "1.0"))
    } else {
        format!("{} ", or("gain", "1.0"))
    }
}

fn random(kind: u32, names: [&str; 2], usual: [&str; 2], or: &dyn Fn(&str, &str) -> String) -> String {
    let [first, second] = names;
    format!(
        "{kind} {} {} {} {} ",
        or("ts", "0"),
        or("td", "0"),
        or(first, usual[0]),
        or(second, usual[1])
    )
}

/// Every parameter with a value, in order, but not the AC ones when the source has them apart.
fn plain_args(field: &str, params: &[Param], ac_apart: bool) -> String {
    let mut args = String::new();
    for param in params {
        if ac_apart && (param.name == "ac" || param.name == "ph") {
            continue;
        }
        let value = to_spice(&param.value);
        if !value.is_empty() {
            args += &value;
            args.push(' ');
        }
    }
    // ngspice 46 repeats a pulse that has no period, so one without is told to happen once.
    let has = |name: &str| params.iter().any(|p| p.name == name && !p.value.is_empty());
    if field == "PULSE" && !has("per") && !has("np") {
        args += "0 1 ";
    }
    args
}

/// The points of a piecewise linear source in SPICE's notation, expressions in braces kept whole.
fn pwl_values(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if !word.is_empty() {
            let spiced = if word.starts_with('{') {
                braced(word)
            } else {
                to_spice(word)
            };
            out.push_str(&spiced);
            out.push(' ');
            word.clear();
        }
    };
    for c in text.chars() {
        match c {
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            _ => {}
        }
        if c.is_whitespace() && depth == 0 {
            flush(&mut word, &mut out);
        } else {
            word.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// An expression in braces with its numbers in SPICE's notation, so that `1M` stays mega.
fn braced(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut at = 0;
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    while at < chars.len() {
        let c = chars[at];
        let after_word = at > 0 && is_word(chars[at - 1]);
        let starts_number = c.is_ascii_digit() || (c == '.' && chars.get(at + 1).is_some_and(char::is_ascii_digit));
        if after_word || !starts_number {
            out.push(c);
            at += 1;
            continue;
        }
        let start = at;
        while at < chars.len() && (chars[at].is_ascii_digit() || chars[at] == '.') {
            at += 1;
        }
        if matches!(chars.get(at), Some('e' | 'E')) {
            let mut end = at + 1;
            if matches!(chars.get(end), Some('+' | '-')) {
                end += 1;
            }
            let digits = end;
            while chars.get(end).is_some_and(char::is_ascii_digit) {
                end += 1;
            }
            if end > digits {
                at = end;
            }
        }
        let prefix = chars.get(at).is_some_and(|c| "afpnumkKMGTPE".contains(*c));
        if prefix && !chars.get(at + 1).is_some_and(char::is_ascii_alphabetic) {
            at += 1;
        }
        out += &to_spice(&chars[start..at].iter().collect::<String>());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(field: &str, given: &[(&str, &str)]) -> String {
        let mut all = params(field, true);
        for (name, value) in given {
            let at = all.iter().position(|p| p.name == *name).unwrap();
            set(&mut all, at, value);
        }
        line(
            field,
            crate::model::kinds::from_fields("V", field).unwrap().function,
            &all,
        )
    }

    #[test]
    fn sources_write_as_kicad_does() {
        assert_eq!(source("DC", &[("dc", "12")]), "DC 12 ");
        let sine = [("dc", "0"), ("ampl", "1"), ("f", "1k"), ("ac", "1")];
        assert_eq!(source("SIN", &sine), "DC 0 SIN( 0 1 1k 0 0 0 ) AC 1  ");
        assert_eq!(source("SIN", &[("ampl", "5"), ("f", "1k")]), "DC 0 SIN( 0 5 1k ) ");
        let pulse = [("y2", "1"), ("tw", "1u")];
        assert_eq!(source("PULSE", &pulse), "PULSE( 0 1 0 0 0 1u 0 1 ) ");
        let train = [
            ("y1", "0"),
            ("y2", "5"),
            ("td", "1u"),
            ("tr", "1u"),
            ("tf", "1u"),
            ("tw", "10u"),
            ("per", "24u"),
        ];
        assert_eq!(source("PULSE", &train), "PULSE( 0 5 1u 1u 1u 10u 24u ) ");
        assert_eq!(source("PWL", &[("pwl", "0 0 1M {1M+t}")]), "PWL( 0 0 1Meg {1Meg+t} ) ");
        assert_eq!(
            source("WHITENOISE", &[("rms", "1m"), ("dt", "1u")]),
            "TRNOISE( 1m 1u 0 0 0 0 0 ) "
        );
    }
}
