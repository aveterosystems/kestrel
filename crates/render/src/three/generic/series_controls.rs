//! Heights of what is worked by hand, each from its maker's datasheet, in the same form as `series`. Data only:
//! `heights` looks them up.

#[rustfmt::skip]
pub(super) const CONTROLS: &[(&str, f64, &str)] = &[
    // Trimmers
    ("BOURNS_3339*HORIZONTAL", 9.53, "Bourns 3339"),
    ("BOURNS_3386*VERTICAL", 4.83, "Bourns 3386"),
    ("BOURNS_3386*HORIZONTAL", 9.53, "Bourns 3386"),
    ("BOURNS_3214G", 3.9, "Bourns 3214"),
    ("BOURNS_3214J", 3.71, "Bourns 3214"),
    ("BOURNS_3214W", 5.3, "Bourns 3214"),
    ("BOURNS_3214X", 5.7, "Bourns 3214"),
    ("BOURNS_3224G", 3.9, "Bourns 3224"),
    ("BOURNS_3224J", 3.71, "Bourns 3224"),
    ("BOURNS_3224W", 5.3, "Bourns 3224"),
    ("BOURNS_3224X", 5.7, "Bourns 3224"),
    ("BOURNS_3269P", 5.21, "Bourns 3269"),
    ("BOURNS_3269W", 7.44, "Bourns 3269"),
    ("BOURNS_3269X", 7.44, "Bourns 3269"),
    ("BOURNS_3314R", 2.55, "Bourns 3314"),
    ("BOURNS_TC33X", 1.2, "Bourns TC33"),
    ("VISHAY_T73Y", 4.87, "Vishay T73"),
    ("VISHAY_T73X", 7.0, "Vishay T73"),
    ("VISHAY_T93", 10.0, "Vishay T93"),
    ("VISHAY_TS53", 2.7, "Vishay TS53"),
    ("VISHAY_T7-Y", 5.85, "Vishay T7"),
    ("VISHAY_43", 6.4, "Vishay 43"),
    // Potentiometers and encoders: the height of the body where the shaft lies
    ("VISHAY_148*HORIZONTAL", 12.5, "Vishay 148"),
    ("VISHAY_248*HORIZONTAL", 12.7, "Vishay 248"),
    ("BOURNS_PTV09*VERTICAL", 20.0, "Bourns PTV09"),
    ("BOURNS_PTV112*VERTICAL", 20.0, "Bourns PTV112"),
    ("BOURNS_HORIZONTAL_PEL12D", 13.2, "Bourns PEL12D"),
    ("BOURNS_VERTICAL_PEL12D", 21.0, "Bourns PEL12D"),
    ("BOURNS_HORIZONTAL_PEC12R", 13.4, "Bourns PEC12R"),
    ("BOURNS_VERTICAL_PEC12R", 20.0, "Bourns PEC12R"),
    // Switches
    ("WS-SLTV", 6.4, "Würth WS-SLTV"),
    ("GT-TC155X", 0.6, "G-Switch GT-TC155X"),
    ("SW_MEC_5G", 6.4, "MEC 5G"),
    ("SW_PUSH-12MM", 7.3, "E-Switch TL1100"),
];
