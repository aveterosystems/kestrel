//! One part of each kind that is known by its library or maker: its leads land on the pads as KiCad draws them, it
//! stays inside the courtyard, and it is as high as its table says.

use ecad_model::to_mm;

use super::{
    tests::layers,
    tests_outlined::{drawn, rectangle},
    *,
};

/// A pad: its number, where, how large, and whether a pin goes through.
type Land = (&'static str, [f64; 2], [f64; 2], bool);

/// Builds a part with `body` as its outline, left, top, right and bottom, and checks how it stands.
fn stands(name: &str, body: [f64; 4], lands: &[Land], family: Family, height: f64) -> Generic {
    let around = lands.iter().fold(body, |[l, t, r, b], (_, [x, y], [w, h], _)| {
        let (w, h) = (w / 2.0, h / 2.0);
        [l.min(x - w), t.min(y - h), r.max(x + w), b.max(y + h)]
    });
    let pads: Vec<_> = lands.iter().map(|(n, at, ..)| (*n, *at)).collect();
    let mut part = drawn(name, "", &rectangle(body), around, &pads);
    for (pad, (_, _, [w, h], hole)) in part.pads.iter_mut().zip(lands) {
        pad.size = (ecad_model::mm(*w), ecad_model::mm(*h));
        if !hole {
            pad.kind = ecad_model::PadKind::Smd;
            pad.drill = None;
        }
    }
    let generic = generic(&part, &layers()).unwrap_or_else(|| panic!("{name} is a block"));
    assert_eq!(generic.family, family, "{name}");
    assert_eq!(to_mm(generic.sizes.height), height, "{name}");
    let fit = generic.fit;
    let good = fit.leads > 0 && fit.on_pads == fit.leads && fit.inside_courtyard == Some(true);
    assert!(good, "{name}: {fit:?}");
    generic
}

/// Two rows of two pads each, `across` apart.
fn two_rows(across: f64, pitch: f64, size: [f64; 2], hole: bool) -> Vec<Land> {
    let (x, y) = (across / 2.0, pitch / 2.0);
    let at = [("1", [-x, -y]), ("2", [-x, y]), ("3", [x, y]), ("4", [x, -y])];
    at.map(|(n, at)| (n, at, size, hole)).to_vec()
}

#[test]
fn chips_named_by_their_maker_go_by_their_library() {
    let flat = two_rows(2.8, 0.5, [0.6, 0.25], false);
    let body = [-1.5, -1.5, 1.5, 1.5];
    stands("Package_DFN_QFN:Texas_RGT0004A_WQFN-4", body, &flat, Family::Qfn, 0.75);
    stands("Package_CSP:Analog_LFCSP-4", body, &flat, Family::Qfn, 0.9);
    stands(
        "Package_CSP:ST_WLCSP-4_Die437",
        body,
        &two_rows(0.4, 0.4, [0.2, 0.2], false),
        Family::Bga,
        0.6,
    );
    let leads = two_rows(5.0, 1.27, [1.6, 0.6], false);
    let body = [-1.95, -2.4, 1.95, 2.4];
    stands("Package_SO:Infineon_PG-DSO-4", body, &leads, Family::Soic, 1.5);
    // The same library has packages with pads under their edge.
    let flat = two_rows(3.8, 1.27, [0.8, 0.6], false);
    stands("Package_SO:PowerPAK_SO-4", body, &flat, Family::Qfn, 0.9);
}

#[test]
fn packages_in_holes_and_their_sockets_stand_on_their_pins() {
    let holes = two_rows(7.62, 2.54, [1.6, 1.6], true);
    let body = [-3.18, -3.9, 3.18, 3.9];
    stands("Package_DIP:DIP-4_W7.62mm", body, &holes, Family::Dip, 4.6);
    stands(
        "Package_DIP:DIP-4_W7.62mm_Socket",
        [-5.2, -3.9, 5.2, 3.9],
        &holes,
        Family::IcSocket,
        5.1,
    );
    let body = [-5.0, -5.0, 5.0, 5.0];
    let pads = two_rows(8.1, 1.27, [1.9, 0.7], false);
    stands("Package_LCC:PLCC-4", body, &pads, Family::JLeaded, 4.4);
    let row: Vec<Land> = vec![
        ("1", [-2.54, 0.0], [1.8, 1.8], true),
        ("2", [2.54, 0.0], [1.8, 1.8], true),
    ];
    stands(
        "Package_SIP:SIP2_Housing",
        [-5.0, -1.6, 5.0, 1.6],
        &row,
        Family::Sip,
        7.4,
    );
}

#[test]
fn a_led_has_its_well_and_a_power_led_its_dome() {
    let pads = two_rows(2.8, 1.4, [1.0, 0.8], false);
    let body = [-1.75, -1.4, 1.75, 1.4];
    let led = stands("LED_SMD:LED_Cree-PLCC4_3.2x2.8mm_CCW", body, &pads, Family::TopLed, 1.7);
    assert!(led.mesh().pieces.len() >= 3);
    stands(
        "LED_SMD:LED_Cree-XP",
        [-1.75, -1.75, 1.75, 1.75],
        &pads,
        Family::PowerLed,
        2.03,
    );
}
