//! SPICE directives written as text on the sheets, such as `.tran 1u 10m` or `.include`.
//!
//! Ported from KiCad: eeschema/netlist_exporters/netlist_exporter_spice.cpp, ReadDirectives and
//! WriteDirectives.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

/// The dot commands that make a text a directive.
const DIRECTIVES: &[&str] = &[
    ".AC", ".CONTROL", ".CSPARAM", ".DISTO", ".DC", ".ELSE", ".ELSEIF", ".END", ".ENDC", ".ENDIF", ".ENDS", ".FOUR",
    ".FUNC", ".GLOBAL", ".IC", ".IF", ".INCLUDE", ".LIB", ".MEAS", ".MODEL", ".NODESET", ".NOISE", ".OP", ".OPTIONS",
    ".PARAM", ".PLOT", ".PRINT", ".PROBE", ".PZ", ".SAVE", ".SENS", ".SP", ".SUBCKT", ".TEMP", ".TF", ".TITLE",
    ".TRAN", ".WIDTH",
];

/// The analyses, which only one text should ask for.
const ANALYSES: &[&str] = &[".AC", ".DC", ".TRAN", ".OP", ".DISTO", ".NOISE", ".PZ", ".SENS", ".TF"];

/// Whether a text on a sheet is for SPICE: a line of it starts with a dot command, or couples two
/// inductors as `K1 L1 L2 0.9`.
pub fn is_directive(text: &str) -> bool {
    text.lines().filter(|l| !l.is_empty()).any(|line| {
        let line = line.to_uppercase();
        if line.starts_with('.') {
            return DIRECTIVES.iter().any(|d| starts_with_word(&line, d));
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let [k, l1, l2, _, ..] = words[..] else { return false };
        k.starts_with('K') && l1.starts_with('L') && l2.starts_with('L')
    })
}

/// Whether a directive asks for an analysis, which the user's own choice replaces.
pub fn is_analysis(directive: &str) -> bool {
    let upper = directive.to_uppercase();
    upper.starts_with('.') && ANALYSES.iter().any(|a| starts_with_word(&upper, a))
}

fn starts_with_word(line: &str, word: &str) -> bool {
    line == word || line.starts_with(&format!("{word} "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directives_are_told_from_notes() {
        assert!(is_directive(".tran 1u 10m"));
        assert!(is_directive("Note\n.include models.lib"));
        assert!(is_directive("K1 L1 L2 0.9"));
        assert!(!is_directive("K1 L1 L2"));
        assert!(!is_directive("Keep away from the edge"));
        assert!(!is_directive(".transient"));
        assert!(is_analysis(".TRAN 1u 1m"));
        assert!(is_analysis(".op"));
        assert!(!is_analysis(".param k=1"));
    }
}
