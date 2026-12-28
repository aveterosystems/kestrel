//! Diodes that conduct from a supply straight to ground, such as a TVS diode the wrong way round. KiCad doesn't look for
//! them.

use ecad_model::PinKind;
use ecad_nets::{Net, diode_ends, is_ground, net_short};

use super::Kind;
use super::checker::{Checker, Pin};

pub(super) fn check(c: &mut Checker) {
    let parts: Vec<Vec<Pin>> = c.pins.iter().flatten().cloned().collect();
    for pins in parts {
        let Some((anode, cathode)) = pins.first().and_then(|pin| diode_ends(pin.definition)) else {
            continue;
        };
        let end = |end| pins.iter().find(|pin| std::ptr::eq(pin.pin, end)).map(Pin::spot);
        let (Some(anode), Some(cathode)) = (end(anode), end(cathode)) else {
            continue;
        };
        let net = |(instance, item): super::Spot| c.nets.net(instance as usize, item);
        let (Some(from), Some(to)) = (net(anode), net(cathode)) else {
            continue;
        };
        if is_supply(c, from) && is_ground(c.nets.name(to)) {
            let name = c.pages[anode.0 as usize].reference(pins[0].owner);
            let text = format!(
                "{name} conducts from {} to {}. Turn it round.",
                c.net_name(anode),
                c.net_name(cathode)
            );
            c.report(Kind::DiodeAcrossSupply, vec![anode, cathode], text);
        }
    }
}

/// Whether a net is a positive supply: it feeds something or is fed, and isn't named as a ground or a negative one.
fn is_supply(c: &Checker, net: Net) -> bool {
    let name = net_short(c.nets.name(net)).to_uppercase();
    let is_negative = name.starts_with('-') || ["V-", "VEE", "NEG"].iter().any(|part| name.contains(part));
    let is_power = |pin: &Pin| matches!(pin.pin.kind, PinKind::PowerIn | PinKind::PowerOut);
    let groups = c.nets.groups_of(net).iter().map(|&n| &c.nets.groups()[n as usize]);
    !is_ground(&name) && !is_negative && groups.flat_map(|group| c.pins_on(group)).any(|pin| is_power(&pin))
}
