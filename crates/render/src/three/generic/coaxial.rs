//! Round connectors with a threaded or a snap-on barrel: SMA, SMB, MMCX, U.FL, BNC, and those of M8 sensor cables.
//! Each is built with its barrel up, and laid on its back when it leaves the board's edge.

use super::{
    Form, Generic,
    solid::{Solid, circle, colour},
    tails::tails,
};

/// The barrel of one series, in millimetres: its diameter, how far it stands out of the base, and its metal.
struct Barrel {
    size: f64,
    long: f64,
    metal: ecad_step::Colour,
}

fn barrel(generic: &Generic) -> Barrel {
    let is = |key: &str| generic.name.contains(key);
    let (size, long, metal) = match () {
        // The threads of IEC 61169-15 (1/4-36 UNS), and the bayonet of IEC 61169-8.
        () if is("BNC") => (9.7, 13.0, colour::TIN),
        () if is("SMB") => (3.7, 5.0, colour::GOLD),
        () if is("MMCX") => (3.0, 2.2, colour::GOLD),
        () if is("U.FL") => (2.0, 0.85, colour::GOLD),
        () if is("COAXIALSWITCH") => (1.5, 0.5, colour::GOLD),
        () if is("M8") => (8.0, 8.0, colour::TIN),
        () if is("LEMO") => (7.0, 7.0, colour::TIN),
        () => (6.35, 7.6, colour::GOLD),
    };
    Barrel { size, long, metal }
}

/// A connector whose barrel points up, or to the front, which is towards negative y.
pub(super) fn coaxial(generic: &Generic, solid: &mut Solid) {
    let [length, width, height] = generic.mm();
    let side = generic.form != Form::Upright;
    let mut barrel = barrel(generic);
    let [deep, thick] = if side { [width, height] } else { [height, width] };
    barrel.size = barrel.size.min(length).min(thick);
    let base = (deep - barrel.long).max(deep * 0.15);
    let square = [length, thick].map(|v| v.min(barrel.size * 1.6).max(barrel.size));
    let mut part = Solid::default();
    let block = if side { square } else { [length, thick] };
    // The base of a BNC for a board is plastic.
    let plain = generic.housing == colour::BODY && generic.name.contains("BNC");
    let body = if plain { colour::BODY } else { barrel.metal };
    part.cuboid(
        body,
        [-block[0] / 2.0, -block[1] / 2.0, 0.0],
        [block[0] / 2.0, block[1] / 2.0, base],
    );
    let radius = barrel.size / 2.0;
    part.tube(barrel.metal, [radius * 0.78, radius], [base, deep]);
    let inner = [radius * 0.78; 2];
    let many = generic.name.contains("M8");
    let fill = if many { colour::BODY } else { colour::WHITE };
    part.cylinder(fill, [0.0, 0.0], inner, [base, deep - barrel.long * 0.25]);
    let pins = if many {
        circle([0.0, 0.0], radius * 0.4).into_iter().step_by(8).collect()
    } else {
        vec![[0.0, 0.0]]
    };
    for at in pins {
        part.cylinder(colour::GOLD, at, [radius * 0.14; 2], [base, deep - barrel.long * 0.1]);
    }
    if generic.name.contains("BNC") {
        for side in [-1.0, 1.0] {
            let (a, b) = (side * (radius - 0.1), side * (radius + 0.9));
            part.cuboid(barrel.metal, [a.min(b), -0.9, deep - 5.0], [a.max(b), 0.9, deep - 3.2]);
        }
    } else if barrel.size > 6.0 {
        // The rings stand for its thread.
        for i in 0..5 {
            let z = deep - barrel.long * (0.12 + 0.13 * f64::from(i));
            part.tube(barrel.metal, [radius - 0.1, radius + 0.12], [z - 0.35, z]);
        }
    }
    if side {
        let edge = generic.name.contains("EDGEMOUNT");
        let middle = if edge { 0.0 } else { thick.min(block[1]) / 2.0 };
        solid.tip(part, [width / 2.0, middle]);
    } else {
        solid.join(part);
    }
    tails(generic, solid, [length, width], &[0.3]);
}
