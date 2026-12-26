//! The choices for the 3D model and the panel, folded away with the others: what the model holds, and how the panel
//! is laid out and held together.

use gpui::{AnyElement, Context, IntoElement};

use super::{Choices, panel::PanelChoices};
use crate::{
    NAME,
    widgets::{Seg, choice, heading, seg},
    workspace::Workspace,
};

const COUNTS: [u32; 6] = [1, 2, 3, 4, 5, 6];
const SPACINGS: [f64; 4] = [1.6, 2.0, 3.0, 5.0];
const RAILS: [f64; 4] = [0.0, 5.0, 8.0, 10.0];

impl Workspace {
    pub(super) fn step_choices(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let choices = &self.settings.export;
        let tick = |name, on, set: fn(&mut Choices, bool), cx: &mut Context<Self>| {
            self.export_tick(name, "", on, true, cx, set).into_any_element()
        };
        vec![
            heading("3D model").into_any_element(),
            tick("Parts' 3D models", choices.step_parts, |c, on| c.step_parts = on, cx),
            tick(
                "Outer copper layers",
                choices.step_copper,
                |c, on| c.step_copper = on,
                cx,
            ),
            tick("Silkscreen", choices.step_silk, |c, on| c.step_silk = on, cx),
            self.small_print(format!(
                "Parts with a missing 3D model use {NAME}'s own package model. Same origin as the other files."
            )),
        ]
    }

    pub(super) fn panel_choices(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let panel = &self.settings.export.panel_layout;
        let counts = |id, now: u32, set: fn(&mut PanelChoices, u32), cx: &mut Context<Self>| {
            let names = COUNTS.map(|n| choice(n.to_string())).into();
            let on = COUNTS.iter().position(|n| *n == now);
            seg(id, Seg::Wide, names, on, &self.theme, cx, move |this, i, _, cx| {
                this.choose(cx, |c| set(&mut c.panel_layout, COUNTS[i]));
            })
            .into_any_element()
        };
        let lengths = |id, list: [f64; 4], now: f64, set: fn(&mut PanelChoices, f64), cx: &mut Context<Self>| {
            let name = |v: f64| if v == 0.0 { "None".to_owned() } else { format!("{v} mm") };
            let names = list.map(|v| choice(name(v))).into();
            let on = list.iter().position(|v| (v - now).abs() < 1e-9);
            seg(id, Seg::Wide, names, on, &self.theme, cx, move |this, i, _, cx| {
                this.choose(cx, |c| set(&mut c.panel_layout, list[i]));
            })
            .into_any_element()
        };
        let joins = ["Tabs with mouse bites", "V-score"].map(choice).into();
        let joins = seg(
            "panelJoins",
            Seg::Wide,
            joins,
            Some(usize::from(panel.scored)),
            &self.theme,
            cx,
            |this, i, _, cx| {
                this.choose(cx, |c| c.panel_layout.scored = i == 1);
            },
        );
        let tick = |name, on, set: fn(&mut PanelChoices, bool), cx: &mut Context<Self>| {
            self.export_tick(name, "", on, true, cx, move |c, on| set(&mut c.panel_layout, on))
                .into_any_element()
        };
        vec![
            heading("Panel").into_any_element(),
            self.small_print("Rows".to_owned()),
            counts("panelRows", panel.rows, |p, n| p.rows = n, cx),
            self.small_print("Columns".to_owned()),
            counts("panelColumns", panel.columns, |p, n| p.columns = n, cx),
            heading("Held by").into_any_element(),
            joins.into_any_element(),
            self.small_print("Space between boards".to_owned()),
            lengths("panelSpacing", SPACINGS, panel.spacing, |p, v| p.spacing = v, cx),
            self.small_print("Rails above and below".to_owned()),
            lengths("panelRails", RAILS, panel.rail, |p, v| p.rail = v, cx),
            tick("Fiducials on the rails", panel.fiducials, |p, on| p.fiducials = on, cx),
            tick(
                "Tooling holes in the corners",
                panel.tooling_holes,
                |p, on| p.tooling_holes = on,
                cx,
            ),
            self.small_print(
                "V-scored boards have no gap between them. The panel is saved as a new KiCad board. This board \
                    isn't changed."
                    .to_owned(),
            ),
        ]
    }
}
