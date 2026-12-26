//! How heat fades from a part across its pad and the bare laminate around it.

use crate::*;

/// A diode in SMB on one square inch of 1 oz copper, in the middle of a board of 3 × 3 inches, with thermocouples
/// across the board (onsemi, AND8222, pages 10 and 11, figure 14). Read off to 0.5 K/W and 0.3 mm. The pad is in two
/// halves, 1.5 mm apart by the photograph. The note does not give the board's thickness, how it stood or its surface.
#[test]
#[ignore = "slow"]
fn diode_on_a_square_inch() {
    let mut t = Table::new("onsemi AND8222");
    let mut b = board(2, 35.0, 1.6);
    edge(&mut b, slab(-38.1, -38.1, 38.1, 38.1));
    copper(&mut b, A, F, vec![slab(-12.7, -12.7, 12.7, -0.75)]);
    copper(&mut b, GND, F, vec![slab(-12.7, 0.75, 12.7, 12.7)]);
    let lead = |n, y, net| smd(n, Point::mm(0.0, y), PadShape::Rect, 2.0, 2.0, net, F);
    add(
        &mut b,
        part("D", Point::ZERO, vec![lead("1", -2.5, A), lead("2", 2.5, GND)]),
    );
    // The chart holds the mean of 0.75 and 1.5 W.
    let runs = [0.75, 1.5].map(|watts| (watts, warmed(&b, "D", watts, |_| ())));
    let corner = std::f64::consts::FRAC_1_SQRT_2;
    for (way, across, off, measured) in [
        (
            "centre line",
            [1.0, 0.0],
            1.0,
            [(3.9, 43.1), (10.2, 31.8), (23.7, 9.3), (34.4, 3.6)],
        ),
        (
            "diagonal",
            [corner, corner],
            0.0,
            [(4.0, 40.4), (17.9, 31.4), (30.8, 3.7), (40.8, 1.1)],
        ),
    ] {
        for (mm, kelvin) in measured {
            // The centre line runs in the gap. The thermocouples on it were soldered to the copper beside it.
            let at = Point::mm(across[0] * mm, across[1] * mm + off);
            let each = |(watts, (s, h)): &(f64, (Setup, Heat))| (h.at(F, at).unwrap() - s.air.ambient_c) / watts;
            let mean = runs.iter().map(each).sum::<f64>() / 2.0;
            let (s, h) = &runs[1].1;
            t.row(&format!("{way}, {mm} mm, 1 W"), rise_in(h, s, mean), kelvin);
        }
    }
    t.finish();
}
