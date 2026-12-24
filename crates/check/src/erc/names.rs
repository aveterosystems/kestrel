//! What to call things in the text of a finding.

use ecad_model::*;
use ecad_nets::{Item, Owner, property, unescape};

use super::Spot;
use super::checker::{Checker, Pin};

impl Checker<'_> {
    /// Such as `pin 3 (VCC) of U1` or `label CLK`.
    pub fn name(&self, spot: Spot) -> String {
        if let Some(pin) = self.pin(spot) {
            return self.pin_name(pin);
        }
        let (instance, item) = spot;
        let page = &self.pages[instance as usize];
        let sheet = page.sheet();
        let known = match item {
            Item::Symbol(i) => sheet.symbols.get(i as usize).map(|s| page.full_reference(s)),
            Item::Label(i) => sheet.labels.get(i as usize).map(|l| {
                let kind = match l.kind {
                    LabelKind::Local => "label",
                    LabelKind::Global(_) => "global label",
                    LabelKind::Hierarchical(_) => "hierarchical label",
                    LabelKind::Directive => "net class label",
                };
                format!("{kind} {}", page.shown(Owner::Label(i as usize), &l.text))
            }),
            Item::Sheet(i) => sheet.children.get(i as usize).map(|c| format!("sheet {}", c.name)),
            Item::SheetPin(i, n) => sheet.children.get(i as usize).and_then(|c| {
                let pin = c.pins.get(n as usize)?;
                let text = page.shown(Owner::Child(i as usize), &pin.text);
                Some(format!("pin {text} of sheet {}", c.name))
            }),
            _ => None,
        };
        let plain = || match item {
            Item::Wire(i) if sheet.wires.get(i as usize).is_some_and(|w| w.kind == WireKind::Bus) => "a bus",
            Item::Wire(_) => "a wire",
            Item::Junction(_) => "a junction",
            Item::NoConnect(_) => "a no-connect mark",
            Item::BusEntry(_) => "a bus entry",
            Item::Field(..) => "a field",
            _ => "a text",
        };
        known.unwrap_or_else(|| plain().to_owned())
    }

    fn pin_name(&self, pin: &Pin) -> String {
        let page = &self.pages[pin.instance as usize];
        let reference = page.full_reference(pin.owner);
        if pin.definition.power {
            let value = property(&pin.owner.properties, "Value").unwrap_or("");
            return format!("power symbol {}", page.shown(Owner::Symbol(pin.symbol as usize), value));
        }
        let (number, name) = (&pin.pin.number, unescape(&pin.pin.name));
        if name.is_empty() || name == "~" || *name == **number {
            format!("pin {number} of {reference}")
        } else {
            format!("pin {number} ({name}) of {reference}")
        }
    }

    /// The name of the net something is on, as it is shown.
    pub fn net_name(&self, (instance, item): Spot) -> String {
        let net = self.nets.net(instance as usize, item);
        unescape(net.map_or("", |n| self.nets.name(n)))
    }
}

/// `text` with a capital at its start.
pub(super) fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    letters
        .next()
        .map_or(String::new(), |c| c.to_uppercase().chain(letters).collect())
}

/// `a`, `a and b` or `a, b and c`.
pub(super) fn listed(all: &[String]) -> String {
    match all {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// What a pin does, for the middle of a sentence.
pub(super) fn kind_name(kind: PinKind) -> &'static str {
    match kind {
        PinKind::Input => "input",
        PinKind::Output => "output",
        PinKind::Bidirectional => "bidirectional",
        PinKind::TriState => "tri-state",
        PinKind::Passive => "passive",
        PinKind::Free => "free",
        PinKind::Unspecified => "unspecified",
        PinKind::PowerIn => "power input",
        PinKind::PowerOut => "power output",
        PinKind::OpenCollector => "open collector",
        PinKind::OpenEmitter => "open emitter",
        PinKind::NoConnect => "no-connect",
    }
}
