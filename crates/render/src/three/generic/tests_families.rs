//! One part of each kind that is known by its library or maker: its leads land on the pads as KiCad draws them, it
//! stays inside the courtyard, and it is as high as its table says.

use ecad_model::to_mm;

use super::{
    tests::layers,
    tests_outlined::{drawn, rectangle},
    *,
};

/// A pad: its number, where, how large, and whether a pin goes through.
pub(super) type Land = (&'static str, [f64; 2], [f64; 2], bool);

/// Builds a part with `body` as its outline, left, top, right and bottom, and checks how it stands.
pub(super) fn stands(name: &str, body: [f64; 4], lands: &[Land], family: Family, height: f64) -> Generic {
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
pub(super) fn two_rows(across: f64, pitch: f64, size: [f64; 2], hole: bool) -> Vec<Land> {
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

#[test]
fn jacks_and_sockets_open_away_from_their_pins() {
    // A row of pins at the top as drawn, so the front is below: the metal or plastic reaches down to the outline's end.
    let row: Vec<Land> = vec![
        ("1", [-2.0, 0.0], [1.6, 1.6], true),
        ("2", [2.0, 0.0], [1.6, 1.6], true),
    ];
    let cases = [
        (
            "Connector_Audio:Jack_3.5mm_X_Horizontal",
            [-3.0, -1.0, 3.0, 13.0],
            Family::AudioJack,
            5.5,
        ),
        (
            "Connector_Audio:Jack_XLR_Neutrik_NC3MAH_Horizontal",
            [-13.0, -1.5, 13.0, 20.5],
            Family::Xlr,
            24.7,
        ),
        (
            "Connector_BarrelJack:BarrelJack_X_Horizontal",
            [-4.5, -1.0, 4.5, 13.0],
            Family::PowerJack,
            11.0,
        ),
        (
            "Connector_RJ:RJ45_X_Horizontal",
            [-8.0, -4.0, 8.0, 17.0],
            Family::ModularJack,
            13.4,
        ),
        (
            "Connector_USB:USB_A_X_Horizontal",
            [-7.2, -1.0, 7.2, 13.0],
            Family::UsbSocket,
            7.0,
        ),
        (
            "Connector_Card:microSD_HC_X",
            [-7.0, -1.0, 7.0, 14.0],
            Family::CardSocket,
            1.7,
        ),
        (
            "Connector_Coaxial:BNC_X_Horizontal",
            [-7.0, -3.0, 7.0, 22.0],
            Family::Coaxial,
            14.5,
        ),
        (
            "Connector_AMASS:AMASS_XT60PW-F_1x02_P7.20mm_Horizontal",
            [-8.0, 2.0, 8.0, 16.0],
            Family::PowerPlug,
            8.2,
        ),
        (
            "Connector_DIN:DIN41612_B_1x2_Male_Horizontal",
            [-15.0, 2.0, 15.0, 14.0],
            Family::DinConnector,
            11.0,
        ),
    ];
    for (name, body, family, height) in cases {
        let jack = stands(name, body, &row, family, height);
        let solid = jack.solid();
        // Its opening is where the triangles across the front leave most of it free.
        let covered = |y: f64| {
            let across = solid
                .triangles()
                .map(|(_, t)| t)
                .filter(move |t| t.iter().all(|p| (f64::from(p[1]) - y).abs() < 0.02));
            let area = across.map(|[a, b, c]| {
                let side = |p: [f32; 3]| [p[0] - a[0], p[2] - a[2]].map(f64::from);
                let ([ax, az], [bx, bz]) = (side(b), side(c));
                (ax * bz - az * bx).abs() / 2.0
            });
            area.sum::<f64>()
        };
        let half = to_mm(jack.sizes.width) / 2.0;
        assert!(
            covered(-half) < covered(half) * 0.95,
            "{name}: {} {}",
            covered(-half),
            covered(half)
        );
        // And it lies below as the footprint is drawn, where y points up in a model.
        let front = jack.turn.out([0.0, -1.0]);
        assert_eq!(front, [0.0, -1.0], "{name}");
    }
}

#[test]
fn bare_metal_parts_stand_on_their_only_pad() {
    let hole: Vec<Land> = vec![("1", [0.0, 0.0], [2.5, 2.5], true)];
    let round = [-0.65, -0.65, 0.65, 0.65];
    // The pin is 11 mm long, of which 3 mm are in the board and under it.
    stands("Connector_Pin:Pin_D1.3mm_L11.0mm", round, &hole, Family::Pin, 8.0);
    let body = [-1.6, -1.6, 1.6, 1.6];
    stands("TestPoint:TestPoint_Keystone_5010", body, &hole, Family::TestPoint, 4.6);
    let flat: Vec<Land> = vec![("1", [0.0, 0.0], [4.0, 2.4], false)];
    let body = [-1.8, -1.0, 1.8, 1.0];
    stands("TestPoint:TestPoint_Keystone_5015", body, &flat, Family::TestPoint, 1.4);
    stands("Connector:SpringContact_X", body, &flat, Family::SpringContact, 2.4);
}
