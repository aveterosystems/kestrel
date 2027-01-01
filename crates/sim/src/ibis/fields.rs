//! What KiCad's `Sim.*` fields say of an IBIS model on a symbol, as eeschema/sim/sim_model_ibis.cpp reads them.
//!
//! A symbol with `Sim.Device` IBIS takes the model `Sim.Ibis.Model` of the pin `Sim.Ibis.Pin` of the component
//! `Sim.Name` in the file `Sim.Library`. `Sim.Pins` says which of the symbol's pins is the model's pin 2, its signal,
//! which KiCad also calls IN/OUT. The types DCDRIVER, RECTDRIVER and PRBSDRIVER drive, and DEVICE only receives.

use super::Corner;

/// An IBIS model on one pin of a symbol, as its fields say.
#[derive(Clone, Debug, PartialEq)]
pub struct FromFields {
    /// The symbol's pin, which is the pad of its footprint with the same number.
    pub pad: String,
    /// `Sim.Library`, as written: from the project's folder if it is not a whole path.
    pub file: String,
    pub component: String,
    pub ibis_pin: String,
    /// Empty if the field is missing, which KiCad refuses.
    pub model: String,
    pub drives: bool,
    /// The corner of the supply, from `vcc` in `Sim.Params`.
    pub corner: Option<Corner>,
}

/// Reads the fields of a symbol, given by name. `None` unless it has an IBIS model whose signal pin can be told.
pub fn from_fields<'a>(field: impl Fn(&str) -> Option<&'a str>) -> Option<FromFields> {
    let text = |name: &str| field(name).unwrap_or("").trim().to_owned();
    if !text("Sim.Device").eq_ignore_ascii_case("IBIS") || text("Sim.Ibis.Diff") == "1" {
        return None;
    }
    let pins = text("Sim.Pins");
    let signal = |model: &str| model.eq_ignore_ascii_case("2") || model.eq_ignore_ascii_case("IN/OUT");
    let pad = pins
        .split_whitespace()
        .filter_map(|pair| pair.split_once('='))
        .find(|(_, model)| signal(model))
        .map(|(symbol, _)| symbol.to_owned())
        // KiCad gives a symbol without the field its pins in order, so the second is the signal.
        .unwrap_or_else(|| "2".into());
    let corner = text("Sim.Params").split_whitespace().find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        name.eq_ignore_ascii_case("vcc")
            .then(|| match value.to_ascii_lowercase().as_str() {
                "min" => Corner::Minimum,
                "max" => Corner::Maximum,
                _ => Corner::Typical,
            })
    });
    let kind = text("Sim.Type").to_ascii_uppercase();
    Some(FromFields {
        pad,
        file: text("Sim.Library"),
        component: text("Sim.Name"),
        ibis_pin: text("Sim.Ibis.Pin"),
        model: text("Sim.Ibis.Model"),
        drives: kind.contains("DRIVER"),
        corner,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(fields: &[(&str, &'static str)]) -> Option<FromFields> {
        from_fields(|name| fields.iter().find(|(n, _)| *n == name).map(|(_, v)| *v))
    }

    #[test]
    fn the_fields_of_kicads_ibis_demo_are_read() {
        // As U4 of KiCad's demos/simulation/ibis is drawn.
        let driver = read(&[
            ("Sim.Device", "IBIS"),
            ("Sim.Type", "RECTDRIVER"),
            ("Sim.Pins", "1=GND 2=IN/OUT"),
            ("Sim.Name", "Virtual"),
            ("Sim.Library", "ibis_v1_1.ibs"),
            ("Sim.Ibis.Pin", "4"),
            ("Sim.Ibis.Model", "Output"),
            ("Sim.Params", "ton=100n toff=100n td=0 n=50"),
        ])
        .unwrap();
        assert_eq!((driver.pad.as_str(), driver.ibis_pin.as_str()), ("2", "4"));
        assert_eq!(
            (driver.file.as_str(), driver.model.as_str()),
            ("ibis_v1_1.ibs", "Output")
        );
        assert!(driver.drives && driver.corner.is_none());
        let receiver = read(&[
            ("Sim.Device", "IBIS"),
            ("Sim.Type", "DEVICE"),
            ("Sim.Pins", "7=1 3=2"),
            ("Sim.Params", "vcc=max"),
        ])
        .unwrap();
        assert!(!receiver.drives && receiver.pad == "3" && receiver.corner == Some(Corner::Maximum));
    }

    #[test]
    fn other_models_and_pairs_are_not_read() {
        assert_eq!(read(&[("Sim.Device", "SUBCKT")]), None);
        assert_eq!(read(&[("Sim.Device", "IBIS"), ("Sim.Ibis.Diff", "1")]), None);
        assert_eq!(read(&[]), None);
    }
}
