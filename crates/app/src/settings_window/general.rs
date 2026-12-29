//! Units, grids, updates, and where the settings are.

use ecad_model::Nm;
use gpui::{Context, ParentElement, Styled, div, prelude::*, px};

use super::{Group, Row, rows::Of};
use crate::{
    grids::{MeasuredFrom, step_in_words},
    settings::{Settings, Unit, home::from_home},
    symbol_editor::SYMBOL_GRIDS,
    widgets::button,
    workspace::Workspace,
};

const UNITS: [(Unit, &str); 2] = [(Unit::Mm, "mm"), (Unit::Mil, "mil")];

impl Workspace {
    pub(super) fn general_settings(&self, cx: &mut Context<Self>) -> Vec<Group> {
        let (settings, usual) = (&self.settings, Settings::default());
        let unit = settings.unit;
        let grid = |nm: Nm| (nm, format!("{} {}", step_in_words(nm as f64, unit), unit.name()));
        let of_board = settings.grids.all(unit).into_iter().map(grid).collect();
        let of_symbols = SYMBOL_GRIDS.map(grid);
        let units = vec![
            self.seg_row(
                ("unit", "Units"),
                &UNITS,
                Of {
                    now: unit,
                    usual: usual.unit,
                    set: |this, unit, cx| {
                        this.settings.unit = unit;
                        this.follow_sheet_style(cx);
                        this.keep_setting(cx);
                    },
                },
                cx,
            )
            .found_by("millimetres inches"),
            self.list_row(
                ("boardGrid", "Board grid"),
                of_board,
                Of {
                    now: settings.grids.step(),
                    usual: usual.grids.step(),
                    set: Self::choose_grid,
                },
                cx,
            ),
            self.list_row(
                ("measuredFrom", "Coordinates from"),
                MeasuredFrom::ALL.map(|from| (from, from.title().to_owned())).into(),
                Of {
                    now: settings.grids.measured_from,
                    usual: usual.grids.measured_from,
                    set: |this, from, cx| {
                        this.settings.grids.measured_from = from;
                        this.keep_setting(cx);
                    },
                },
                cx,
            )
            .found_by("origin page corner drill"),
            self.list_row(
                ("symbolGrid", "Symbol grid"),
                of_symbols.into(),
                Of {
                    now: settings.symbol_grid,
                    usual: usual.symbol_grid,
                    set: Self::set_symbol_grid,
                },
                cx,
            ),
        ];
        let updates = Row::whole(
            "Check for updates at startup new version release",
            self.release_rows(cx),
        );
        let mut groups = vec![
            Group::new("Units and grid", units),
            Group::new("Updates", vec![updates]),
        ];
        groups.extend(
            self.settings_file_row(cx)
                .map(|row| Group::new("Settings file", vec![row])),
        );
        groups
    }

    /// Where the settings are, for whoever wants to copy them to another computer.
    fn settings_file_row(&self, cx: &mut Context<Self>) -> Option<Row> {
        let path = self.settings_file.path.clone()?;
        let shown = from_home(&path);
        let show =
            button("showSettings", "Show in folder", &self.theme).on_click(cx.listener(move |this, _, _, cx| {
                // It may not have been written yet.
                this.save_settings();
                cx.reveal_path(&path);
            }));
        let show = div().flex_none().ml(px(12.)).child(show);
        Some(Row::new(shown, show).found_by("location folder copy"))
    }
}
