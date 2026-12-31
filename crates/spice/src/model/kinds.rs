//! Every kind of model KiCad knows: the fields that name it and what SPICE calls it.
//!
//! Taken from KiCad: eeschema/sim/sim_model.cpp, SIM_MODEL::DeviceInfo, TypeInfo and SpiceInfo,
//! in the order of its TYPE list, which decides what a library's `.model` is taken for.
//! Copyright (C) 2022 Mikolaj Wielgus
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

/// What writes the lines of a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ideal,
    Behavioural,
    Source,
    /// A source controlled by a voltage (`E`, `G`) or a current (`H`, `F`).
    Controlled,
    Mutual,
    Line,
    Switch,
    Potentiometer,
    /// A device built into ngspice, by its family in `instance_params`.
    Ngspice(&'static str),
    Subcircuit,
    Xspice,
    Ibis,
    Raw,
}

/// One kind of model.
#[derive(Clone, Copy, Debug)]
pub struct Type {
    /// `Sim.Device`.
    pub device: &'static str,
    /// `Sim.Type`.
    pub field: &'static str,
    /// The first letter of its line in SPICE.
    pub prefix: &'static str,
    /// The type of its `.model` line.
    pub model_type: &'static str,
    /// The function of a source, such as `SIN`.
    pub function: &'static str,
    pub level: &'static str,
    /// A `.model` without a level is of this kind.
    pub default_level: bool,
    pub version: &'static str,
    pub kind: Kind,
}

const fn ty(device: &'static str, field: &'static str, prefix: &'static str, kind: Kind) -> Type {
    Type {
        device,
        field,
        prefix,
        model_type: "",
        function: "",
        level: "",
        default_level: false,
        version: "",
        kind,
    }
}

const fn model(
    device: &'static str,
    field: &'static str,
    prefix: &'static str,
    model_type: &'static str,
    level: &'static str,
    family: &'static str,
) -> Type {
    Type {
        model_type,
        level,
        ..ty(device, field, prefix, Kind::Ngspice(family))
    }
}

const fn usual(mut kind: Type) -> Type {
    kind.default_level = true;
    kind
}

const fn version(mut kind: Type, version: &'static str) -> Type {
    kind.version = version;
    kind
}

const fn source(device: &'static str, field: &'static str, function: &'static str) -> Type {
    Type {
        function,
        ..ty(device, field, device, Kind::Source)
    }
}

const fn spiced(mut kind: Type, model_type: &'static str) -> Type {
    kind.model_type = model_type;
    kind
}

use Kind::*;

/// In KiCad's order.
pub const TYPES: &[Type] = &[
    ty("R", "", "R", Ideal),
    ty("R", "POT", "A", Potentiometer),
    ty("R", "=", "R", Behavioural),
    ty("C", "", "C", Ideal),
    ty("C", "=", "C", Behavioural),
    ty("L", "", "L", Ideal),
    ty("L", "=", "L", Behavioural),
    ty("K", "", "K", Mutual),
    spiced(ty("TLINE", "", "O", Line), "LTRA"),
    spiced(ty("TLINE", "RLGC", "O", Line), "LTRA"),
    spiced(ty("SW", "V", "S", Switch), "SW"),
    spiced(ty("SW", "I", "W", Switch), "CSW"),
    model("D", "", "D", "D", "", "DIODE"),
    model("NPN", "VBIC", "Q", "NPN", "4", "VBIC"),
    model("PNP", "VBIC", "Q", "PNP", "4", "VBIC"),
    usual(model("NPN", "GUMMELPOON", "Q", "NPN", "1", "BJT")),
    usual(model("PNP", "GUMMELPOON", "Q", "PNP", "1", "BJT")),
    model("NPN", "HICUML2", "Q", "NPN", "8", "HICUM2"),
    model("PNP", "HICUML2", "Q", "PNP", "8", "HICUM2"),
    usual(model("NJFET", "SHICHMANHODGES", "J", "NJF", "1", "JFET")),
    usual(model("PJFET", "SHICHMANHODGES", "J", "PJF", "1", "JFET")),
    model("NJFET", "PARKERSKELLERN", "J", "NJF", "2", "JFET2"),
    model("PJFET", "PARKERSKELLERN", "J", "PJF", "2", "JFET2"),
    usual(model("NMES", "STATZ", "Z", "NMF", "1", "MES")),
    usual(model("PMES", "STATZ", "Z", "PMF", "1", "MES")),
    model("NMES", "YTTERDAL", "Z", "NMF", "2", "MESA"),
    model("PMES", "YTTERDAL", "Z", "PMF", "2", "MESA"),
    model("NMES", "HFET1", "Z", "NMF", "5", "HFET1"),
    model("PMES", "HFET1", "Z", "PMF", "5", "HFET1"),
    model("NMES", "HFET2", "Z", "NMF", "6", "HFET2"),
    model("PMES", "HFET2", "Z", "PMF", "6", "HFET2"),
    model("NMOS", "VDMOS", "M", "VDMOS NCHAN", "", "VDMOS"),
    model("PMOS", "VDMOS", "M", "VDMOS PCHAN", "", "VDMOS"),
    usual(model("NMOS", "MOS1", "M", "NMOS", "1", "MOS1")),
    usual(model("PMOS", "MOS1", "M", "PMOS", "1", "MOS1")),
    model("NMOS", "MOS2", "M", "NMOS", "2", "MOS2"),
    model("PMOS", "MOS2", "M", "PMOS", "2", "MOS2"),
    model("NMOS", "MOS3", "M", "NMOS", "3", "MOS3"),
    model("PMOS", "MOS3", "M", "PMOS", "3", "MOS3"),
    model("NMOS", "BSIM1", "M", "NMOS", "4", "BSIM1"),
    model("PMOS", "BSIM1", "M", "PMOS", "4", "BSIM1"),
    model("NMOS", "BSIM2", "M", "NMOS", "5", "BSIM2"),
    model("PMOS", "BSIM2", "M", "PMOS", "5", "BSIM2"),
    model("NMOS", "MOS6", "M", "NMOS", "6", "MOS6"),
    model("PMOS", "MOS6", "M", "PMOS", "6", "MOS6"),
    model("NMOS", "MOS9", "M", "NMOS", "9", "MOS9"),
    model("PMOS", "MOS9", "M", "PMOS", "9", "MOS9"),
    model("NMOS", "BSIM3", "M", "NMOS", "8", "BSIM3"),
    model("PMOS", "BSIM3", "M", "PMOS", "8", "BSIM3"),
    model("NMOS", "B4SOI", "M", "NMOS", "10", "B4SOI"),
    model("PMOS", "B4SOI", "M", "PMOS", "10", "B4SOI"),
    model("NMOS", "BSIM4", "M", "NMOS", "14", "BSIM4"),
    model("PMOS", "BSIM4", "M", "PMOS", "14", "BSIM4"),
    model("NMOS", "B3SOIFD", "M", "NMOS", "55", "B3SOIFD"),
    model("PMOS", "B3SOIFD", "M", "PMOS", "55", "B3SOIFD"),
    model("NMOS", "B3SOIDD", "M", "NMOS", "56", "B3SOIDD"),
    model("PMOS", "B3SOIDD", "M", "PMOS", "56", "B3SOIDD"),
    model("NMOS", "B3SOIPD", "M", "NMOS", "57", "B3SOIPD"),
    model("PMOS", "B3SOIPD", "M", "PMOS", "57", "B3SOIPD"),
    model("NMOS", "HISIM2", "M", "NMOS", "68", "HISIM2"),
    model("PMOS", "HISIM2", "M", "PMOS", "68", "HISIM2"),
    version(model("NMOS", "HISIMHV1", "M", "NMOS", "73", "HISIMHV1"), "1.2.4"),
    version(model("PMOS", "HISIMHV1", "M", "PMOS", "73", "HISIMHV1"), "1.2.4"),
    version(model("NMOS", "HISIMHV2", "M", "NMOS", "73", "HISIMHV2"), "2.2.0"),
    version(model("PMOS", "HISIMHV2", "M", "PMOS", "73", "HISIMHV2"), "2.2.0"),
    source("V", "DC", "DC"),
    source("V", "SIN", "SIN"),
    source("V", "PULSE", "PULSE"),
    source("V", "EXP", "EXP"),
    source("V", "AM", "AM"),
    source("V", "SFFM", "SFFM"),
    ty("E", "", "E", Controlled),
    ty("H", "", "H", Controlled),
    source("V", "PWL", "PWL"),
    source("V", "WHITENOISE", "TRNOISE"),
    source("V", "PINKNOISE", "TRNOISE"),
    source("V", "BURSTNOISE", "TRNOISE"),
    source("V", "RANDUNIFORM", "TRRANDOM"),
    source("V", "RANDGAUSSIAN", "TRRANDOM"),
    source("V", "RANDEXP", "TRRANDOM"),
    source("V", "RANDPOISSON", "TRRANDOM"),
    ty("V", "=", "B", Behavioural),
    source("I", "DC", "DC"),
    source("I", "SIN", "SIN"),
    source("I", "PULSE", "PULSE"),
    source("I", "EXP", "EXP"),
    source("I", "AM", "AM"),
    source("I", "SFFM", "SFFM"),
    ty("G", "", "G", Controlled),
    ty("F", "", "F", Controlled),
    source("I", "PWL", "PWL"),
    source("I", "WHITENOISE", "TRNOISE"),
    source("I", "PINKNOISE", "TRNOISE"),
    source("I", "BURSTNOISE", "TRNOISE"),
    source("I", "RANDUNIFORM", "TRRANDOM"),
    source("I", "RANDGAUSSIAN", "TRRANDOM"),
    source("I", "RANDEXP", "TRRANDOM"),
    source("I", "RANDPOISSON", "TRRANDOM"),
    ty("I", "=", "B", Behavioural),
    ty("SUBCKT", "", "X", Subcircuit),
    ty("XSPICE", "", "A", Xspice),
    ty("IBIS", "DEVICE", "X", Ibis),
    ty("IBIS", "DCDRIVER", "X", Ibis),
    ty("IBIS", "RECTDRIVER", "X", Ibis),
    ty("IBIS", "PRBSDRIVER", "X", Ibis),
    ty("SPICE", "", "", Raw),
];

/// The kind the `Sim.Device` and `Sim.Type` fields name.
pub fn from_fields(device: &str, field: &str) -> Option<&'static Type> {
    TYPES.iter().find(|t| t.device == device && t.field == field)
}

/// What a library's `.model` of this type and level is. `None` when KiCad does not know it, and
/// passes it on to ngspice as it is.
///
/// Ported from KiCad: eeschema/sim/spice_model_parser.cpp, ReadTypeFromSpiceStrings.
pub fn from_model(model_type: &str, level: &str, version: &str) -> Option<&'static Type> {
    let level = level.split('.').next().unwrap_or("");
    let upper = model_type.to_uppercase();
    let vdmos = upper.starts_with("VDMOS");
    let pchan = upper.contains("PCHAN");
    TYPES.iter().filter(|t| !t.model_type.is_empty()).find(|t| {
        if t.model_type.starts_with("VDMOS") && vdmos {
            return t.model_type.ends_with(if pchan { "PCHAN" } else { "NCHAN" });
        }
        upper.starts_with(t.model_type)
            && t.version == version
            && (t.level == level || (t.default_level && level.is_empty()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_models_find_their_kind() {
        let kind = |t: &str, level: &str| from_model(t, level, "").map(|k| (k.device, k.field));
        assert_eq!(kind("NPN", ""), Some(("NPN", "GUMMELPOON")));
        assert_eq!(kind("npn", "4"), Some(("NPN", "VBIC")));
        assert_eq!(kind("D", ""), Some(("D", "")));
        assert_eq!(kind("NMOS", "8"), Some(("NMOS", "BSIM3")));
        assert_eq!(kind("VDMOS Pchan", ""), Some(("PMOS", "VDMOS")));
        assert_eq!(kind("SW", ""), Some(("SW", "V")));
        assert_eq!(kind("potentiometer", ""), None);
    }

    #[test]
    fn fields_find_their_kind() {
        assert_eq!(from_fields("V", "SIN").map(|t| t.function), Some("SIN"));
        assert_eq!(from_fields("R", "").map(|t| t.kind), Some(Kind::Ideal));
        assert!(from_fields("V", "SINE").is_none());
    }
}
