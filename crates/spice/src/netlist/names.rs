//! Net names as ngspice can read them.
//!
//! Ported from KiCad: eeschema/netlist_exporters/netlist_exporter_spice.cpp, ConvertToSpiceMarkup
//! and GenerateItemPinNetName.
//! Copyright (C) 1992-2013 jp.charras at wanadoo.fr
//! Copyright (C) 2013 SoftPLC Corporation, Dick Hollenbeck <dick@softplc.com>
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

/// The name SPICE gives a net, from its name on the schematic. `V_{OUT}` is `VOUT`, `~{CLK}` is
/// `_CLK`, and a local `/0` or `/GND` is the ground node, as a global one is. A pin on no net gets
/// `NC-1`, `NC-2` and on, from `unconnected`.
pub fn spice_name(net: &str, unconnected: &mut u32) -> String {
    let mut name = plain(&ecad_nets::unescape(net));
    name = name.replace(['%', '(', ')', ',', '[', ']', '<', '>', '~', ' '], "_");
    if name.ends_with("/0") && !name.ends_with("//0") {
        name = "0".into();
    }
    if name.eq_ignore_ascii_case("/gnd") {
        name.remove(0);
    }
    if name.starts_with("//") {
        name = name.replacen("//", "/root/", 1);
    }
    if name.is_empty() {
        name = format!("NC-{unconnected}");
        *unconnected += 1;
    }
    name
}

/// The text without KiCad's markup: an overbar keeps a `~` before its text, as `~{CLK}` is
/// another signal than `CLK`; subscripts and superscripts are only drawn so.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut open = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if matches!(c, '~' | '_' | '^') && chars.peek() == Some(&'{') {
            chars.next();
            open += 1;
            if c == '~' {
                out.push('~');
            }
        } else if c == '}' && open > 0 {
            open -= 1;
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_kicad() {
        let name = |net: &str| spice_name(net, &mut 1);
        assert_eq!(name("Net-(C3-Pad1)"), "Net-_C3-Pad1_");
        assert_eq!(name("unconnected-(Q1-Substrat-Pad4)"), "unconnected-_Q1-Substrat-Pad4_");
        assert_eq!(name("/V_{OUT}"), "/VOUT");
        assert_eq!(name("~{CLK}"), "_CLK");
        assert_eq!(name("/power/0"), "0");
        assert_eq!(name("/GND"), "GND");
        assert_eq!(name("GND"), "GND");
        assert_eq!(name("//foo"), "/root/foo");
        let mut count = 1;
        assert_eq!(spice_name("", &mut count), "NC-1");
        assert_eq!(spice_name("", &mut count), "NC-2");
    }
}
