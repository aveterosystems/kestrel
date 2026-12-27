//! Heights of series of connectors, each from its maker's datasheet, in the same form as `series`. Data only: `heights`
//! looks them up.

#[rustfmt::skip]
pub(super) const CONNECTORS: &[(&str, f64, &str)] = &[
    // From wires to a board
    ("JST_J2100*VERTICAL", 15.5, "JST J2000"),
    ("JST_J2100*HORIZONTAL", 14.95, "JST J2000"),
    ("JST_JWPF", 16.6, "JST JWPF"),
    ("JST_PH*VERTICAL", 6.0, "JST PH"),
    ("JST_PH*HORIZONTAL", 4.8, "JST PH"),
    ("JST_PHD*VERTICAL", 6.5, "JST PHD"),
    ("JST_PHD*HORIZONTAL", 5.0, "JST PHD"),
    ("JST_PUD*VERTICAL", 9.6, "JST PUD"),
    ("JST_PUD*HORIZONTAL", 8.5, "JST PUD"),
    ("JST_SUR*VERTICAL", 2.7, "JST SUR"),
    ("JST_SUR*HORIZONTAL", 1.75, "JST SUR"),
    ("JST_VH*VERTICAL", 10.9, "JST VH"),
    ("JST_VH*VH-FB*VERTICAL", 15.8, "JST VH, high box type"),
    ("JST_VH*HORIZONTAL", 8.5, "JST VH"),
    ("JST_XA*VERTICAL", 8.8, "JST XA"),
    ("JST_XA*HORIZONTAL", 7.6, "JST XA"),
    ("JST_XH*VERTICAL", 7.0, "JST XH"),
    ("JST_XH*HORIZONTAL", 6.1, "JST XH"),
    ("JST_ZE*VERTICAL", 8.5, "JST ZE"),
    ("JST_ZE*ZESS*VERTICAL", 7.5, "JST ZE"),
    ("JST_ZE*HORIZONTAL", 6.3, "JST ZE"),
    ("JST_ZE*ZESS*HORIZONTAL", 5.8, "JST ZE"),
    ("MOLEX_MINI-FIT_JR*VERTICAL", 12.8, "Molex Mini-Fit Jr 5566"),
    ("HARTING_HAR-FLEXICON*VERTICAL", 6.45, "Harting har-flexicon"),
    ("HARTING_HAR-FLEXICON*HORIZONTAL", 5.0, "Harting har-flexicon"),
    ("HARWIN_GECKO-G125*VERTICAL", 4.9, "Harwin Gecko"),
    ("NS-TECH_GROVE*VERTICAL", 8.1, "NS-Tech 1125S-4P"),
    ("WAGO_734*VERTICAL", 10.3, "WAGO 734"),
    ("WAGO_734*HORIZONTAL", 8.5, "WAGO 734"),
];
