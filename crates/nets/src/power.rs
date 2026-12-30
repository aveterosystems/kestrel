//! Which nets carry power: the supplies and the grounds.

use ecad_model::{PinKind, Schematic};

use crate::{Item, Net, Nets, Page, is_ground, symbol::pins};

/// What a net brings to the parts on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Supply,
    Ground,
}

impl Nets {
    /// Whether a net is a ground, by its name, or a supply, which is any other that parts or power symbols take their
    /// power from. `None` for signals and buses. `schematic` is the one these are the nets of.
    pub fn power(&self, schematic: &Schematic, net: Net) -> Option<Power> {
        if !self.members(net).is_empty() {
            return None;
        }
        if is_ground(self.name(net)) {
            return Some(Power::Ground);
        }
        let mut items = self.items(net).iter();
        items
            .any(|&(instance, item)| takes_power(schematic, instance as usize, item))
            .then_some(Power::Supply)
    }
}

/// Whether something is a pin through which its symbol is powered.
fn takes_power(schematic: &Schematic, instance: usize, item: Item) -> bool {
    let Item::Pin(symbol, pin) = item else { return false };
    let Some(page) = Page::new(schematic, instance) else {
        return false;
    };
    let symbol = page.sheet().symbols.get(symbol as usize);
    let pin = symbol.and_then(|symbol| pins(page.sheet(), symbol, page.unit(symbol)).nth(pin as usize));
    pin.is_some_and(|pin| pin.kind == PinKind::PowerIn)
}
