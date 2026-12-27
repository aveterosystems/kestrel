//! What a footprint's name says of kinds whose names begin with a maker or a series: the family, and the colour the
//! maker's catalogue shows it in. Data only: `outlined` looks it up.

use ecad_step::Colour;

use super::{
    Family::{self, *},
    solid::colour::*,
};

/// The start of the name, or of the library and the name where there is a colon. The longest that fits counts.
#[rustfmt::skip]
pub(super) const KINDS: &[(&str, Family, Colour)] = &[
    // From wires to a board
    ("JST_", WireHeader, WHITE),
    ("JST_NV", LockHeader, WHITE),
    ("JST_VH", LockHeader, WHITE),
    ("JST_J2100", WireHeader, BODY),
    ("MOLEX_CLIK-MATE", WireHeader, WHITE),
    ("MOLEX_DURACLIK", WireHeader, WHITE),
    ("MOLEX_KK", LockHeader, WHITE),
    ("MOLEX_MEGA-FIT", CellHeader, BODY),
    ("MOLEX_MICROCLASP", WireHeader, WHITE),
    ("MOLEX_MICRO-FIT", CellHeader, BODY),
    ("MOLEX_MICRO-LATCH", WireHeader, WHITE),
    ("MOLEX_MINI-FIT_JR", CellHeader, WHITE),
    ("MOLEX_MINI-FIT_SR", CellHeader, BODY),
    ("MOLEX_NANO-FIT", CellHeader, BODY),
    ("MOLEX_PANELMATE", WireHeader, WHITE),
    ("MOLEX_PICO", WireHeader, WHITE),
    ("MOLEX_SABRE", CellHeader, BODY),
    ("MOLEX_SL_", WireHeader, BODY),
    ("MOLEX_SPOX", WireHeader, WHITE),
    ("MOLEX_MILLIGRID", BoxHeader, BODY),
    ("MOLEX_878", BoxHeader, BODY),
    ("HARTING_HAR-FLEXICON", WireHeader, BODY),
    ("HARWIN_GECKO-G125-M", WireHeader, BODY),
    ("HARWIN_GECKO_G125-M", WireHeader, BODY),
    ("HARWIN_LTEK-MALE", WireHeader, BODY),
    ("HIROSE_DF3", WireHeader, WHITE),
    ("HIROSE_DF11", WireHeader, WHITE),
    ("HIROSE_DF13", WireHeader, WHITE),
    ("HIROSE_DF52", WireHeader, WHITE),
    ("HIROSE_DF57", WireHeader, WHITE),
    ("HIROSE_DF63", WireHeader, BODY),
    ("IDC-HEADER", BoxHeader, BODY),
    ("JAE_LY20", WireHeader, WHITE),
    ("JOINT-TECH_C5080", WireHeader, WHITE),
    ("JWT_A3963", LockHeader, WHITE),
    ("NS-TECH_GROVE", WireHeader, WHITE),
    ("SAMTEC_LTMM", WireHeader, BODY),
    ("SAMTEC_T1M", WireHeader, BODY),
    ("STOCKO_MKS", WireHeader, WHITE),
    ("TE_826576", LockHeader, WHITE),
    ("TE_1-826576", LockHeader, WHITE),
    ("TE_2834006", TerminalBlock, GREEN),
    ("TE_AMPSEAL", WireHeader, BODY),
    ("DTF13", WireHeader, GREY),
    ("TE_MATE-N-LOK", CellHeader, WHITE),
    ("WAGO_734", WireHeader, WHITE),
    ("WUERTH_WR-WTB", WireHeader, WHITE),
    ("ZHAOXING_VH", LockHeader, WHITE),
];
