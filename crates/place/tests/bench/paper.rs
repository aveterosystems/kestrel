//! What the paper on Cypress says of itself and others, and its measures.

use super::bookshelf::Design;

/// Wire length in units and net crossings, from its table 4: SA-PCB, NS-Place, NS-Place with the paper's way of taking
/// overlaps out, and Cypress. `None` where that gave nothing.
pub type Row = [Option<(f64, f64)>; 4];

#[rustfmt::skip]
pub const TABLE: [Row; 10] = [
    [Some((18_200.0, 122.3)), Some((7_900.0, 82.1)), Some((7_400.0, 50.3)), Some((1_600.0, 46.5))],
    [Some((92_600.0, 172.9)), Some((15_400.0, 6.0)), Some((60_800.0, 1643.1)), Some((6_500.0, 36.1))],
    [Some((11_000.0, 81.0)), Some((3_300.0, 60.4)), Some((6_700.0, 96.9)), Some((1_700.0, 52.9))],
    [Some((12_900.0, 8.2)), Some((4_800.0, 0.6)), Some((5_800.0, 11.1)), Some((1_800.0, 6.2))],
    [Some((6_000.0, 23.4)), Some((2_300.0, 16.9)), Some((6_200.0, 46.8)), Some((1_500.0, 20.1))],
    [Some((5_500.0, 56.2)), Some((3_500.0, 31.3)), Some((3_300.0, 55.3)), Some((900.0, 18.4))],
    [Some((11_400.0, 20.7)), Some((6_900.0, 10.5)), Some((7_200.0, 17.3)), Some((700.0, 18.7))],
    [Some((118_300.0, 34.0)), Some((44_000.0, 31.5)), Some((52_000.0, 119.3)), Some((3_700.0, 9.7))],
    [Some((1_322_300.0, 2164.7)), None, None, Some((25_000.0, 809.3))],
    [Some((131_100.0, 123.7)), Some((66_600.0, 105.9)), Some((113_100.0, 157.0)), Some((8_400.0, 84.6))],
];

/// The pins of each net, in units, and whether they are on the bottom.
pub type Pins = Vec<Vec<(f64, f64, bool)>>;

/// The pins of a design whose parts are not turned, where its nodes are.
pub fn pins(design: &Design) -> Pins {
    let pin = |&(node, x, y): &(usize, f64, f64)| {
        let node = &design.nodes[node];
        let (width, height) = node.size;
        (
            node.at.0 + width as f64 / 2.0 + x,
            node.at.1 + height as f64 / 2.0 + y,
            node.is_below,
        )
    };
    design.nets.iter().map(|net| net.iter().map(pin).collect()).collect()
}

/// Half the way round the pins of each net, added up.
pub fn wire_length(pins: &Pins) -> f64 {
    let range = |net: &[(f64, f64, bool)], of: fn(&(f64, f64, bool)) -> f64| {
        let (low, high) = net
            .iter()
            .map(of)
            .fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
        high - low
    };
    pins.iter()
        .filter(|net| net.len() > 1)
        .map(|net| range(net, |p| p.0) + range(net, |p| p.1))
        .sum()
}

/// Net crossings by equations 2 to 5 of the paper: lines from the first pin of each net to its others, and for each
/// two lines of two nets a bell over how close to their middles they cross. With it, how many do cross.
pub fn crossings(pins: &Pins) -> (f64, usize) {
    let mut lines = Vec::new();
    for (n, net) in pins.iter().enumerate() {
        lines.extend(net.iter().skip(1).map(|&to| (n, net[0], to)));
    }
    let bell = |x: f64| match x.abs() {
        x if x <= 0.5 => 1.0 - 2.0 * x * x,
        x if x <= 1.0 => 2.0 * (x - 1.0) * (x - 1.0),
        _ => 0.0,
    };
    let (mut smooth, mut count) = (0.0, 0);
    for (at, &(net, a, b)) in lines.iter().enumerate() {
        for &(other, c, d) in &lines[at + 1..] {
            let on_two_sides = a.2 == b.2 && c.2 == d.2 && a.2 != c.2;
            let across = (a.0 - b.0) * (c.1 - d.1) - (a.1 - b.1) * (c.0 - d.0);
            if net == other || on_two_sides || across == 0.0 {
                continue;
            }
            let t = ((a.0 - c.0) * (c.1 - d.1) - (a.1 - c.1) * (c.0 - d.0)) / across;
            let u = -((a.0 - b.0) * (a.1 - c.1) - (a.1 - b.1) * (a.0 - c.0)) / across;
            smooth += bell(t - 0.5) * bell(u - 0.5);
            count += usize::from((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u));
        }
    }
    (smooth, count)
}
