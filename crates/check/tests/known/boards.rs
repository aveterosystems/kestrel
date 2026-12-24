//! Where what we find on boards differs from KiCad 10.0.0, how many there are, and why.
//!
//! We follow the tip of KiCad's branch 10.0, and the program at hand is the first release of it.

/// The sign says who alone found it: `+` for us, `-` for KiCad.
#[rustfmt::skip]
const KNOWN: &[(char, &str, &str, usize, &str)] = &[
    ('-', "lib_footprint_mismatch", "issue24758.kicad_pcb", 1, "a pad with another size on inner layers, which the model does not hold"),
    ('-', "via_dangling", "issue5830.kicad_pcb", 6, "the file says that no hole joins the zones round it, but they cover them, and filling them again in KiCad makes the two agree"),
    ('-', "track_dangling", "VCU118_REV2-0_071417.kicad_pcb", 22, "pads of a negative size count here as copper, and KiCad reports them as damaged; one arc between a via and an arc for reasons unknown"),
    ('-', "via_dangling", "VCU118_REV2-0_071417.kicad_pcb", 3, "pads of a negative size count here as copper, and KiCad reports them as damaged"),
    ('-', "track_dangling", "qa/data/pcbnew/vme-wren.kicad_pcb", 1, "a track 4 µm long meets the ring of a via, where KiCad looks at its hole alone"),
    ('+', "creepage", "issue21482.kicad_pcb", 10, "ways from round pads, which KiCad 10.0.0 passes by unless they are at the corner of the sheet, and later ones do not"),
    ('+', "creepage", "issue23578.kicad_pcb", 1, "a way round a slot with rounded corners, which KiCad 10.0.0 takes for sharp ones, and later ones do not"),
    ('+', "creepage", "creepage_malformed_edge.kicad_pcb", 1, "KiCad 10.0.0 does not look where the edge has a line too many, and later ones do"),
];

/// Why `count` findings of a kind on a board are only ours or only KiCad's, if that is known.
pub fn reason(sign: char, kind: &str, board: &str, count: usize) -> Option<&'static str> {
    let same = |k: &&(char, &str, &str, usize, &str)| (k.0, k.1, k.3) == (sign, kind, count) && board.ends_with(k.2);
    KNOWN.iter().find(same).map(|k| k.4)
}
