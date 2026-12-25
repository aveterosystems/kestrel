//! Which protocol the user set on a net or a net class, and the protocols of their own.

use ecad_sim::{
    Carrier, Protocol,
    signals::{Kind, LINKS},
};
use gpui::Context;

use crate::{
    simulate::{Figure, signals::typing::picoseconds},
    workspace::Workspace,
};

/// The most letters in the name of a protocol, so that lists can show it.
const LONGEST: usize = 40;

impl Workspace {
    pub(in crate::simulate) fn set_protocol(&mut self, on: Carrier, name: Option<String>, cx: &mut Context<Self>) {
        self.change_signals(cx, |s| s.carry(on, name));
        self.forget_edge_boxes();
        self.speeds_changed(cx);
    }

    pub(super) fn set_protocol_edge(&mut self, i: usize, seconds: f64, cx: &mut Context<Self>) {
        self.change_signals(cx, |s| {
            if let Some(protocol) = s.protocols.get_mut(i) {
                protocol.seconds = seconds;
            }
        });
        self.simulation.fields.retain(|f, _| !matches!(f, Figure::Edge(_)));
        self.speeds_changed(cx);
    }

    /// Takes one of the user's own away, and from the nets it was set on.
    pub(in crate::simulate) fn remove_protocol(&mut self, name: &str, cx: &mut Context<Self>) {
        self.change_signals(cx, |s| s.remove_protocol(name));
        self.forget_edge_boxes();
        self.speeds_changed(cx);
    }

    /// Adds the protocol in the two boxes for a new one, or says what is wrong with it.
    pub(in crate::simulate) fn add_typed_protocol(&mut self, cx: &mut Context<Self>) {
        let typed = |what| {
            let field = self.simulation.fields.get(&what);
            field.map_or(String::new(), |f| f.input.read(cx).value().trim().to_owned())
        };
        let (name, edge) = (typed(Figure::NewProtocol), typed(Figure::NewProtocolEdge));
        match self.new_protocol(name, &edge) {
            Ok(protocol) => {
                self.change_signals(cx, |s| s.protocols.push(protocol));
                for what in [Figure::NewProtocol, Figure::NewProtocolEdge] {
                    self.simulation.fields.remove(&what);
                }
                cx.notify();
            }
            Err(why) => self.flash(why, cx),
        }
    }

    fn new_protocol(&self, name: String, edge: &str) -> Result<Protocol, String> {
        let own = self.simulation.setup.signals.protocols.iter().map(|p| &*p.name);
        let mut taken = own.chain(LINKS.iter().map(|link| link.name)).chain([Kind::SLOW]);
        if name.is_empty() {
            return Err("Type a name for the protocol.".into());
        }
        if name.chars().count() > LONGEST {
            return Err(format!("The name can have up to {LONGEST} letters."));
        }
        if taken.any(|other| other.to_lowercase() == name.to_lowercase()) {
            return Err(format!("There is a protocol called “{name}” already."));
        }
        let seconds = picoseconds(edge).ok_or("Type how fast it rises, from 1 to 1,000,000 ps.")?;
        Ok(Protocol { name, seconds })
    }

    /// They are made again with the figures that count now.
    fn forget_edge_boxes(&mut self) {
        let is_edge = |f: &Figure| matches!(f, Figure::Edge(_) | Figure::ProtocolEdge(_));
        self.simulation.fields.retain(|f, _| !is_edge(f));
    }
}
