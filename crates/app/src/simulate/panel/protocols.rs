//! Choosing which protocol a net or a net class carries, and the table of the user's own protocols.

use ecad_sim::{
    Carrier,
    signals::{Kind, LINKS, Speed},
};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use crate::{
    overlays::{MenuLine, OverlayContent},
    simulate::{Figure, panel::remark},
    widgets::{button, chooser, link, opens, rows::cells},
    workspace::Workspace,
};

/// How wide the box for picoseconds is, with the room beside it.
const EDGE: f32 = 76.;

impl Workspace {
    /// What a signal is in a few letters, with a question mark if that is only a guess.
    pub(super) fn kind_and_guess(&self, speed: &Speed) -> String {
        let name = self.kind_name(speed);
        let short = match speed.kind {
            // The rate is said with the signal itself. In a list its name needs the room.
            Kind::Link(_) => name.split(" at ").next().unwrap_or_default(),
            _ => name,
        };
        let mark = if speed.is_guess() { "?" } else { "" };
        format!("{short}{mark}")
    }

    /// A button that shows `shown` and opens the list of protocols to set on a net or a class.
    pub(super) fn protocol_chooser(&self, on: Carrier, shown: String, cx: &mut Context<Self>) -> AnyElement {
        let (id, label) = match &on {
            Carrier::Net(net) => ("protocol of net", format!("Protocol of {net}")),
            Carrier::Class(class) => ("protocol of class", format!("Protocol of the net class {class}")),
        };
        let id = SharedString::from(format!("{id} {label}"));
        let button = chooser(id, label, shown, &self.theme).h(px(21.));
        let button = opens(button, cx, move |this, at, window, cx| {
            let list = this.protocol_menu(&on);
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        div().flex().min_w_0().child(button).into_any_element()
    }

    fn protocol_menu(&self, on: &Carrier) -> Vec<Option<MenuLine>> {
        let signals = &self.simulation.setup.signals;
        let now = signals.protocol_on(on);
        let line = |shown: &str, name: Option<&str>| {
            let (on, set) = (on.clone(), name.map(str::to_owned));
            let line = MenuLine::new(shown.to_owned(), move |this, _, cx| {
                this.set_protocol(on.clone(), set.clone(), cx)
            });
            Some(line.on(now == name))
        };
        let named = |name| line(name, Some(name));
        let mut list = vec![
            line("Not set", None),
            line("Slow, not reviewed", Some(Kind::SLOW)),
            None,
        ];
        if !signals.protocols.is_empty() {
            list.extend(signals.protocols.iter().map(|p| named(&p.name)));
            list.push(None);
        }
        list.extend(LINKS.iter().map(|link| named(link.name)));
        list
    }

    /// Every net class with the protocol that was set on it.
    pub(super) fn class_protocols(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let board = &self.design.board;
        let classes: Vec<usize> = (0..board.classes.len()).collect();
        let set = |i: usize| {
            let on = Carrier::Class(board.classes[i].name.to_string());
            let name = self.simulation.setup.signals.protocol_on(&on).map(str::to_owned);
            (on, name)
        };
        let (few, more) = self.first_few("class protocols", classes, |i| set(i).1.is_some(), cx);
        let rows = few.into_iter().map(|i| {
            let (on, name) = set(i);
            let chooser = self.protocol_chooser(on, name.unwrap_or("Not set".into()), cx);
            let class = div().truncate().child(board.classes[i].name.to_string());
            cells(vec![(0., class.into_any_element()), (150., chooser)]).into_any_element()
        });
        let mut body: Vec<AnyElement> = rows.collect();
        body.extend(more);
        let about = "What all nets of a class carry. One that is set on a net itself goes before it.";
        body.push(remark(about, &self.theme));
        self.section("Protocols", "", body, window, cx)
    }

    /// The user's own protocols, with boxes for another.
    pub(super) fn own_protocols(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let all = self.simulation.setup.signals.protocols.clone();
        let mut body: Vec<AnyElement> = vec![];
        for (i, protocol) in all.into_iter().enumerate() {
            let label = format!("Rise time of {} in picoseconds", protocol.name);
            let shown = move |_: &Self| in_picoseconds(protocol.seconds);
            let edge = self.figure_field(Figure::ProtocolEdge(i), label, shown, window, cx);
            let name = protocol.name;
            let shown = div().truncate().child(name.clone()).into_any_element();
            let remove = link(("remove protocol", i), "Remove", &self.theme)
                .on_click(cx.listener(move |this, _, _, cx| this.remove_protocol(&name, cx)));
            body.push(self.protocol_row(shown, edge.into_any_element(), remove.into_any_element()));
        }
        let label = "Name of a new protocol";
        let name = self.figure_field(Figure::NewProtocol, label, |_| String::new(), window, cx);
        let label = "Its rise time in picoseconds";
        let edge = self.figure_field(Figure::NewProtocolEdge, label, |_| String::new(), window, cx);
        let add = button("add protocol", "Add", &self.theme)
            .h(px(21.))
            .on_click(cx.listener(|this, _, _, cx| this.add_typed_protocol(cx)));
        body.push(self.protocol_row(
            name.w_full().into_any_element(),
            edge.into_any_element(),
            add.into_any_element(),
        ));
        let about = "A name, and the quickest that its signals rise from 10 to 90 %, in picoseconds. The data sheet of \
                     the part that sends them says that.";
        body.push(remark(about, &self.theme));
        self.section("Your own protocols", "", body, window, cx)
    }

    fn protocol_row(&self, name: AnyElement, edge: AnyElement, act: AnyElement) -> AnyElement {
        cells(vec![(0., name), (EDGE, edge), (-52., act)])
            .h(px(27.))
            .into_any_element()
    }
}

/// Such as "42.5".
pub(super) fn in_picoseconds(seconds: f64) -> String {
    super::signals::plain((seconds * 1e13).round() / 10.)
}
