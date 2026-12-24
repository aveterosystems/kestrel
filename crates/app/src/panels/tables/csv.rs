//! Saving a table as a file of comma-separated values.

use gpui::{Context, Window};

use crate::{layout::TableTab, panels::tables::columns::Table, workspace::Workspace};

impl Table<'_> {
    pub(super) fn csv(&self, rows: &[u32]) -> String {
        let cell = |v: &str| {
            if v.contains(['"', ',', '\n', '\r']) {
                format!("\"{}\"", v.replace('"', "\"\""))
            } else {
                v.to_owned()
            }
        };
        let columns = self.columns();
        let mut out = columns.iter().map(|c| cell(c.title)).collect::<Vec<_>>().join(",") + "\r\n";
        for &r in rows {
            let line = (0..columns.len()).map(|c| {
                let v = self.cell(r as usize, c);
                // The coloured squares have no text of their own, so their names go in.
                if v.text.is_empty() && !v.swatches.is_empty() {
                    cell(
                        &v.swatches
                            .iter()
                            .map(|l| self.design.layer_name(*l))
                            .collect::<Vec<_>>()
                            .join(" "),
                    )
                } else {
                    cell(&v.text)
                }
            });
            out += &(line.collect::<Vec<_>>().join(",") + "\r\n");
        }
        out
    }
}

impl Workspace {
    fn table_csv(&self) -> Option<String> {
        let table = self.table(&self.design, self.settings.layout.dock?);
        (!table.columns().is_empty()).then(|| table.csv(&self.tables.rows))
    }

    pub(crate) fn save_table(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.table_csv() else {
            self.flash("Open a table first.", cx);
            return;
        };
        let what = if self.tables.grouped && self.settings.layout.dock == Some(TableTab::Parts) {
            "bom"
        } else {
            self.table_file_name()
        };
        let name = format!("{}-{what}.csv", self.design.name.replace([' ', '/'], "-"));
        self.save_as(name, move || Ok(text.into_bytes()), window, cx);
    }
}
