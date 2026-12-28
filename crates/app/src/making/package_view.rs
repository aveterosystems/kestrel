//! What is asked of a package: its kind, its sizes, and what is known of the pads.

use ecad_make::footprint::{Density, Style};
use gpui::{AnyElement, Context, IntoElement, Window, div, prelude::*, px};

use super::{
    boxes::Asked,
    package_form::{Field, PackageForm, Row},
};
use crate::{
    overlays::{MenuLine, OverlayContent},
    widgets::{Seg, boxed_chooser, choice, heading, opens, seg, tick},
    workspace::Workspace,
};

/// How many lines of the table of pads are in sight.
const LINES: usize = 9;

/// What a kind is called, with the packages that are of it.
fn name(style: Style) -> &'static str {
    match style {
        Style::GullWing => "Gull-wing leads: SOIC, TSSOP, QFP, SOT-23",
        Style::NoLead => "No leads: QFN, DFN, SON",
        Style::Chip => "Chip: resistors, capacitors",
        Style::Folded => "Moulded, two leads: tantalum, SMA, SMB",
        Style::Melf => "MELF: round, two terminals",
        Style::FlatLead => "Flat leads: SOT-563, SOD-523",
        Style::Balls => "Ball grid: BGA, CSP",
        Style::Lands => "Land grid: LGA",
        Style::Holes => "Through hole: headers, DIP",
        Style::Drawn => "Pads one by one",
    }
}

/// Sets a switch of the form.
type Switch = fn(&mut PackageForm, bool);

impl Workspace {
    pub(super) fn package_questions(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let form = &self.making.package;
        let style = form.style;
        let (around, polarised, exposed) = (form.around, form.polarised, form.exposed);
        let mut out = vec![self.package_chooser(cx), heading("Sizes in mm").into_any_element()];
        if self.making.package.can_have_land() {
            out.push(self.source_of_pads(cx));
        }
        for row in self.making.package.rows() {
            out.push(self.package_row(row, window, cx));
        }
        if style == Style::Drawn {
            out.extend(self.pads_one_by_one(window, cx));
        }
        if style == Style::Holes {
            out.push(self.package_tick(
                "Count down and back up, as on a DIP",
                around,
                |form, on| form.around = on,
                cx,
            ));
        }
        if style.has_two_ends() {
            out.push(self.package_tick(
                "Mark pad 1 as the cathode or plus",
                polarised,
                |form, on| form.polarised = on,
                cx,
            ));
        }
        if self.making.package.can_have_exposed() {
            out.push(self.package_tick("Exposed pad", exposed, |form, on| form.exposed = on, cx));
            for row in self.making.package.exposed_rows() {
                out.push(self.package_row(row, window, cx));
            }
        }
        if style != Style::Drawn && !self.making.package.is_by_land() {
            out.push(heading("Solder fillets").into_any_element());
            out.push(self.density_choice(cx));
        }
        out.push(heading("Footprint").into_any_element());
        out.extend(self.package_names(window, cx));
        out
    }

    fn package_chooser(&self, cx: &mut Context<Self>) -> AnyElement {
        let now = self.making.package.style;
        let button = boxed_chooser("packageKind", "Kind of package", name(now), &self.theme)
            .debug_selector(|| "package kind".into());
        let opened = opens(button, cx, move |this, at, window, cx| {
            let line = |style: Style| {
                let line = MenuLine::new(name(style), move |this, _, cx| {
                    this.making.package.choose(style);
                    this.make_again(cx);
                });
                Some(line.on(style == now))
            };
            let list = Style::ALL.map(line).into();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        div().mt(px(8.)).child(opened).into_any_element()
    }

    fn source_of_pads(&self, cx: &mut Context<Self>) -> AnyElement {
        let by_land = usize::from(self.making.package.by_land);
        let choices = vec![choice("Package drawing"), choice("Land pattern")];
        let pick = |this: &mut Self, i: usize, _: &mut Window, cx: &mut Context<Self>| {
            this.making.package.by_land = i == 1;
            this.make_again(cx);
        };
        let choices = seg("padsFrom", Seg::Wide, choices, Some(by_land), &self.theme, cx, pick);
        div().mb(px(8.)).child(choices).into_any_element()
    }

    fn package_row(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.making.package.kind();
        let asked = row.into_iter().map(|(field, name)| (Asked::Package(kind, field), name));
        self.making_row(asked, window, cx).into_any_element()
    }

    fn pads_one_by_one(&mut self, window: &mut Window, cx: &mut Context<Self>) -> [AnyElement; 4] {
        let from_below = self.making.package.from_below;
        [
            heading("Pads").into_any_element(),
            self.making_hint(
                "A line for each pad: number, x, y, width, height, shape, hole. A slot is 0.6x1.7. A hole without a \
                 number has no copper. From the middle of the body, y down.",
            ),
            self.making_table(LINES, window, cx).mb(px(6.)).into_any_element(),
            self.package_tick("Drawn from below", from_below, |form, on| form.from_below = on, cx),
        ]
    }

    fn package_tick(&self, name: &'static str, on: bool, set: Switch, cx: &mut Context<Self>) -> AnyElement {
        let switch = tick(name, name, on, &self.theme)
            .debug_selector(|| name.into())
            .on_click(cx.listener(move |this, _, _, cx| {
                set(&mut this.making.package, !on);
                this.make_again(cx);
            }));
        div().flex().mb(px(4.)).child(switch).into_any_element()
    }

    fn density_choice(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = Density::ALL
            .iter()
            .position(|density| *density == self.making.package.density);
        let choices = vec![choice("Large"), choice("Normal"), choice("Small")];
        let pick = |this: &mut Self, i: usize, _: &mut Window, cx: &mut Context<Self>| {
            this.making.package.density = Density::ALL[i];
            this.make_again(cx);
        };
        seg("fillets", Seg::Wide, choices, on, &self.theme, cx, pick).into_any_element()
    }

    /// The boxes for its name and where the sizes are from. An empty name is the one KiCad's convention gives.
    fn package_names(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let usual = match &self.making.made {
            Some(super::Made::Footprint(made, _)) if self.making.package.words(Field::Name).is_empty() => {
                made.name.clone()
            }
            _ => String::new(),
        };
        let kind = self.making.package.kind();
        let boxes = [
            (Field::Name, "Name", usual),
            (Field::Source, "Source", "Datasheet and page".to_owned()),
        ];
        let boxes = boxes.map(|(field, name, empty)| {
            let body = self.making_box(Asked::Package(kind, field), name, empty, window, cx);
            crate::library_editor::labelled_boxes(vec![(name, body)], None, &self.theme).into_any_element()
        });
        boxes.into()
    }
}
