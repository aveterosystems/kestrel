//! Parts whose inside was measured by the voltage of a diode on the chip.

use crate::*;

/// An SO-8 on JEDEC boards of one, four and eight layers, painted to an emissivity of 0.92 (Lohan and others,
/// THERMINIC, 1999). The 51.4 K/W they measured from the chip down (page 4) is with paste under the body, where 70 % of
/// the heat goes. In air their package has 89.2 K/W to a board of one temperature, by a solve of their figure 2 and
/// table 2 with the 5 µm of glue they found (tests/so8_package.py), which repeats their own 48.0 K/W with paste at 50.0.
/// The 82.3 K/W to the top is measured (page 4). Page 2 has tracks on both faces of the thicker builds, page 4 the
/// laminate, and page 3 the two inner signal layers, whose 20 % of copper counts here as an even foil a fifth as thick.
#[test]
#[ignore = "slow"]
fn small_outline_package() {
    let mut t = Table::new("Nokia");
    // Depths of the planes, and what lies between all layers.
    for (name, gaps_mm, planes, measured) in [
        (
            "1 layer",
            vec![1.6],
            vec![],
            vec![(0.0, 124.3), (2.0, 100.2), (5.0, 88.6)],
        ),
        (
            "4 layers",
            vec![0.36, 0.71, 0.36],
            vec![1, 2],
            vec![(0.0, 84.9), (2.0, 77.2), (5.0, 74.3)],
        ),
        ("8 layers", vec![0.2; 7], vec![1, 3, 4, 6], vec![(0.0, 83.3)]),
    ] {
        let mut b = board(gaps_mm.len() + 1, 35.0, 1.6);
        gaps(&mut b, &gaps_mm);
        edge(&mut b, slab(0.0, 0.0, 76.2, 114.3));
        let faces = if gaps_mm.len() > 1 {
            vec![F, LayerId(gaps_mm.len() as u8)]
        } else {
            vec![F]
        };
        let signals: &[u8] = if gaps_mm.len() > 3 { &[2, 5] } else { &[] };
        for &l in planes.iter().chain(signals) {
            copper(&mut b, GND, LayerId(l), vec![slab(1.1, 1.1, 75.1, 75.1)]);
        }
        let mut pads = vec![];
        for i in 0..8 {
            let (side, row) = (if i < 4 { -1.0 } else { 1.0 }, (i % 4) as f64 - 1.5);
            let at = Point::mm(38.1 + side * 2.7, 39.0 + row * 1.27);
            pads.push(smd(&i.to_string(), at, PadShape::Rect, 1.55, 0.6, NetId::NONE, F));
            let end = Point::mm(38.1 + side * 27.6, 39.0 + row * 2.5);
            for &l in &faces {
                track(&mut b, NetId::NONE, l, 0.25, at, end);
            }
        }
        // Figure 2: 5 mm along the rows of leads and 4 mm across.
        let body = slab(36.1, 36.5, 40.1, 41.5);
        let u = with_body(&b, part("U", Point::ZERO, pads), "SOIC-8", body);
        add(&mut b, u);
        for (speed, celsius) in measured {
            let (s, h) = warmed(&b, "U", 0.5, |s| {
                s.air.ambient_c = 20.0;
                (s.air.speed, s.air.wind_from) = (speed, Some(WindFrom::Left));
                s.air.emissivity = 0.92;
                (s.laminate.through, s.laminate.along) = (0.29, 0.81);
                for l in ["F.Cu", "B.Cu"] {
                    s.copper.thickness_um.insert(l.into(), 70.0);
                }
                for l in signals {
                    s.copper.thickness_um.insert(format!("In{l}.Cu"), 7.0);
                }
                s.parts[0].junction_to_board = Some(89.2);
                s.parts[0].junction_to_case = Some(82.3);
            });
            t.row(
                &if speed > 0.0 {
                    format!("SO-8, {name}, 0.5 W, {speed} m/s")
                } else {
                    format!("SO-8, {name}, 0.5 W")
                },
                rise_in(&h, &s, h.parts[0].junction.unwrap() - 20.0),
                celsius - 20.0,
            );
        }
    }
    t.finish();
}

/// TO-252 on a JEDEC board with one layer, two joined layers and four (ROHM, 64AN140E). The note says neither the
/// power nor whether its curves were measured, so 1 W is assumed. Its 2 K/W from the chip to the top on four layers
/// (page 2), where hardly any heat goes that way, stands for the way to the tab.
#[test]
#[ignore = "slow"]
fn transistor_on_jedec_boards() {
    let mut t = Table::new("ROHM 64AN140E");
    let mut case = |name: &str, gaps_mm: &[f64], areas: &[[f64; 2]], kelvin: f64| {
        let mut b = board(gaps_mm.len() + 1, 70.0, 1.6);
        gaps(&mut b, gaps_mm);
        edge(&mut b, slab(0.0, 0.0, 76.2, 114.3));
        for (l, &[wide, high]) in areas.iter().enumerate() {
            // Pages 5 to 8: the copper ends with the tab, short of the leads. Planes lie under all of it.
            let low = if high > 70.0 { 1.0 } else { 41.6 - high };
            let copper_there = slab(38.1 - wide / 2.0, low, 38.1 + wide / 2.0, low + high);
            copper(&mut b, A, LayerId(l as u8), vec![copper_there]);
        }
        if areas.len() > 1 {
            for i in 0..36 {
                let at = |i: i32| 38.1 + 1.2 * (i as f64 - 2.5);
                via(&mut b, A, Point::mm(at(i % 6), at(i / 6)), 0.6, 0.3);
            }
        }
        // Pages 3 and 5: the two leads, and the tracks of 0.254 mm to the connector.
        let lead = |n, x| smd(n, Point::mm(x, 44.35), PadShape::Rect, 1.5, 2.5, NetId::NONE, F);
        for x in [35.8, 40.4] {
            track(&mut b, NetId::NONE, F, 0.254, Point::mm(x, 44.35), Point::mm(x, 104.0));
        }
        let tab = smd("2", Point::mm(38.1, 38.1), PadShape::Rect, 7.0, 7.0, A, F);
        let q = part("Q", Point::ZERO, vec![tab, lead("1", 35.8), lead("3", 40.4)]);
        // The body of TO-252, 6.5 × 6.2 mm, over most of its tab.
        let q = with_body(&b, q, "TO-252", slab(34.85, 36.25, 41.35, 42.47));
        add(&mut b, q);
        let (s, h) = warmed(&b, "Q", 1.0, |s| {
            s.parts[0].junction_to_board = Some(2.0);
            for l in ["In1.Cu", "In2.Cu"].iter().take(areas.len().saturating_sub(2)) {
                s.copper.thickness_um.insert(l.to_string(), 35.0);
            }
        });
        t.row(
            &format!("TO-252, {name}, 1 W"),
            rise_in(&h, &s, h.parts[0].junction.unwrap() - 25.0),
            kelvin,
        );
    };
    // The sides of each area as the drawings on pages 5 and 7 have them.
    for (area, sides, one, two) in [
        (49.0, [7.0, 7.0], 132.2, 97.2),
        (300.0, [20.4, 14.7], 62.0, 51.0),
        (600.0, [30.0, 20.0], 46.7, 39.9),
        (1200.0, [40.0, 30.0], 35.1, 31.2),
    ] {
        case(&format!("1 layer of {area} mm²"), &[1.5], &[sides], one);
        case(&format!("2 layers of {area} mm²"), &[1.46], &[sides, sides], two);
    }
    let plane = [74.2, 74.2];
    case(
        "4 layers, whole planes",
        &[0.46, 0.46, 0.46],
        &[[7.0, 7.0], plane, plane, plane],
        23.2,
    );
    t.finish();
}
