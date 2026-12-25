//! The power symbols that everybody uses, for when there is no library of KiCad to take them from.

use std::path::Path;

use ecad_model::SymbolDef;

/// Those that the menu always has.
pub(super) const USUAL: [&str; 9] = ["GND", "+3V3", "+5V", "+12V", "VCC", "VDD", "GNDA", "Earth", "PWR_FLAG"];

/// One of them as a library would have it: a bar over its pin, or bars under it for a ground.
pub(super) fn drawn(name: &str) -> Option<SymbolDef> {
    let text = text(name);
    let library = ecad_kicad::parse_symbols(text.into_bytes(), Path::new("power.kicad_sym")).ok()?;
    library.with_text(0).ok()
}

fn text(name: &str) -> String {
    let is_ground = name.starts_with("GND") || name == "Earth";
    let bar = |y: f64, half: f64| {
        format!(
            "(polyline (pts (xy -{half} {y}) (xy {half} {y})) (stroke (width 0.254) (type default)) (fill (type none)))"
        )
    };
    let (bars, value, angle) = if is_ground {
        let bars = [bar(-1.27, 1.27), bar(-1.778, 0.762), bar(-2.286, 0.254)].concat();
        (bars, -3.81, 270)
    } else {
        (bar(1.27, 0.762), 3.556, 90)
    };
    let stem = if is_ground { -1.27 } else { 1.27 };
    // The flag says that a net is supplied from outside, which only a pin that gives power can.
    let kind = if name == "PWR_FLAG" { "power_out" } else { "power_in" };
    let reference = if name == "PWR_FLAG" { "#FLG" } else { "#PWR" };
    let look = "(effects (font (size 1.27 1.27)))";
    format!(
        r#"(kicad_symbol_lib (version 20241209) (generator "ecad") (symbol "{name}" (power) (pin_numbers (hide yes))
        (pin_names (offset 0) (hide yes)) (exclude_from_sim no) (in_bom yes) (on_board yes)
        (property "Reference" "{reference}" (at 0 {value} 0) (hide yes) {look})
        (property "Value" "{name}" (at 0 {value} 0) {look})
        (property "Footprint" "" (at 0 0 0) (hide yes) {look}) (property "Datasheet" "" (at 0 0 0) (hide yes) {look})
        (symbol "{name}_0_1" (polyline (pts (xy 0 0) (xy 0 {stem})) (stroke (width 0) (type default))
            (fill (type none))) {bars})
        (symbol "{name}_1_1" (pin {kind} line (at 0 0 {angle}) (length 0) (name "" {look}) (number "1" {look})))))"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_can_be_read_and_has_one_pin_at_its_place() {
        for name in USUAL {
            let symbol = drawn(name).unwrap_or_else(|| panic!("{name} cannot be read"));
            assert_eq!(&*symbol.id, format!("power:{name}"));
            assert!(symbol.power && symbol.written.is_some());
            let pins: Vec<_> = symbol.units.iter().flat_map(|unit| &unit.pins).collect();
            assert_eq!((pins.len(), pins[0].at), (1, ecad_model::Point::ZERO));
        }
    }
}
