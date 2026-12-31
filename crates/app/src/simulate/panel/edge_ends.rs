//! What drives a line and what hangs on its other pins, for the edge along the track.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    overlays::{MenuLine, OverlayContent},
    simulate::{
        Figure,
        panel::{remark, signals::plain},
        signals::USUAL_OHMS,
    },
    widgets::{
        chooser, opens,
        rows::{cells, grey, pairs, row},
    },
    workspace::Workspace,
};

/// How wide the columns for ohms and for picofarads are. The first has the gap between the boxes in it.
const BOXES: [f32; 2] = [78., 66.];

impl Workspace {
    /// The pin that drives, its resistance and the resistor in series with it.
    pub(super) fn driver_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut rows = vec![("Driver".into(), self.driver_chooser(cx))];
        if let (Some(signal), Some(drive), Some((_, is_guess))) =
            (self.simulation.lines.chosen, self.drive(), self.driver())
        {
            let set_by = if is_guess {
                "Pin type in the schematic"
            } else {
                "This net"
            };
            rows.push(row("Set by", set_by));
            if self.driver_has_model() {
                rows.push(row("Driven by", "Its IBIS model"));
            } else {
                let value = drive.ohms.unwrap_or(USUAL_OHMS);
                let ohms = Figure::DriverOhms(signal.net);
                let ohms = self.figure_field(ohms, "Driver resistance in ohms", |_| plain(value), window, cx);
                let is_assumed = drive.ohms.is_none();
                rows.push(("Driver, Ω".into(), self.with_word(ohms, is_assumed)));
            }
            let value = drive.series.map_or(String::new(), plain);
            let series = Figure::SeriesOhms(signal.net);
            let series = self.figure_field(series, "Series resistor in ohms", |_| value, window, cx);
            rows.push(("Series R, Ω".into(), self.with_word(series, false)));
        }
        // Any other rise time is in the box above.
        let is_unknown = |signal| self.speed_of(signal).and_then(|speed| speed.edge()).is_none();
        let is_unknown = |signal| is_unknown(signal) && !self.driver_has_model();
        if let Some(signal) = self.simulation.lines.chosen.filter(|signal| is_unknown(*signal)) {
            rows.push(row(
                "Rise time",
                format!("{} ps, assumed", plain((self.rise_of(signal) * 1e12).round())),
            ));
        }
        pairs(&self.theme, rows)
    }

    /// A box, and beside it whether its figure is only assumed.
    fn with_word(&self, field: gpui::Div, is_assumed: bool) -> AnyElement {
        let word = is_assumed.then(|| div().text_color(self.theme.ink3).child("Assumed"));
        let row = div().flex().items_center().gap(px(8.)).my(px(1.5));
        row.child(field.w(px(76.))).children(word).into_any_element()
    }

    fn driver_chooser(&self, cx: &mut Context<Self>) -> AnyElement {
        let now = self.driver().map(|driver| driver.0);
        let name = now.map_or("Choose a pin".to_owned(), |pin| self.pin_name(pin));
        let button = chooser("edge driver", "Driver", name, &self.theme).h(px(21.));
        let button = opens(button, cx, move |this, at, window, cx| {
            let count = this.route().map_or(0, |route| route.pins.len());
            let line = |pin: usize| {
                let line = MenuLine::new(this.pin_name(pin), move |this, _, cx| this.set_driver(pin, cx));
                Some(line.on(Some(pin) == now))
            };
            let list = (0..count).map(line).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        div().flex().min_w_0().child(button).into_any_element()
    }

    /// A box for the resistance and one for the capacitance on every pin but the driver's.
    pub(super) fn ends_table(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (Some(signal), Some(route)) = (self.simulation.lines.chosen, self.route().cloned()) else {
            return div().into_any_element();
        };
        let driver = self.driver().map(|driver| driver.0);
        let theme = self.theme.clone();
        let mut lines = vec![cells(vec![
            (0., grey("Load", &theme)),
            (BOXES[0], grey("Ω", &theme)),
            (BOXES[1], grey("pF", &theme)),
        ])];
        for (number, pin) in route
            .pins
            .iter()
            .enumerate()
            .filter(|(number, _)| Some(*number) != driver)
        {
            let name = self.pin_name(number);
            let [ohms, farads] = self.end_of(number);
            let mut field = |what, label: String, value: Option<f64>| {
                let value = value.map_or(String::new(), plain);
                self.figure_field(what, label, |_| value, window, cx).into_any_element()
            };
            let ohms = field(
                Figure::EndOhms(signal.net, pin.part, pin.pad),
                format!("Resistance to ground at {name} in ohms"),
                ohms,
            );
            let farads = field(
                Figure::EndFarads(signal.net, pin.part, pin.pad),
                format!("Capacitance to ground at {name} in picofarads"),
                farads.map(|farads| farads * 1e12),
            );
            let name = div().truncate().child(name).into_any_element();
            lines.push(cells(vec![(0., name), (BOXES[0], ohms), (BOXES[1], farads)]).h(px(27.)));
        }
        let about =
            "To ground. Pins without a load are assumed open. Take figures from the data sheet or the IBIS model.";
        div()
            .mt(px(10.))
            .children(lines)
            .child(remark(about, &theme))
            .into_any_element()
    }
}
