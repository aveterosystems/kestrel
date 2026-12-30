//! What a closed panel holds, in a word or two. Its button says so when pointed at.

use crate::{
    layout::Panel,
    workspace::{Selection, View, Workspace},
};

impl Workspace {
    pub(crate) fn panel_in_short(&self, panel: Panel) -> String {
        match panel {
            _ if self.in_library_editor() => String::new(),
            Panel::Browse => match self.drawn_design().facts.part_list.len() {
                1 => "1 part".to_owned(),
                count => format!("{count} parts"),
            },
            Panel::Props => self.selection_in_short(),
            Panel::Simulation => self.results_in_short(),
            Panel::Versions => self
                .versions
                .list
                .as_ref()
                .map_or(String::new(), |list| match list.len() {
                    1 => "1 version".to_owned(),
                    count => format!("{count} versions"),
                }),
            Panel::Assistant => self.assistant_in_short(),
            Panel::History | Panel::Tables => String::new(),
        }
    }

    /// The thing the properties are of.
    pub(crate) fn selection_in_short(&self) -> String {
        if let Some(group) = self.group_name() {
            return group;
        }
        if self.dimension_of(&self.selection.things()).is_some() {
            return "Dimension".to_owned();
        }
        let parts = self.selected_parts();
        match (&self.selection, &parts[..], self.selected_net()) {
            (Selection::Nothing, ..) if self.view == View::Schematic => "Sheet".to_owned(),
            (Selection::Nothing, ..) => "Board".to_owned(),
            (selection, [part], _) if selection.len() == 1 => self.part_reference(*part),
            (selection, _, Some(net)) if selection.len() <= 1 || self.selected_wire().is_some() => {
                self.design.net_marked(net)
            }
            (Selection::Drawn(_), ..) => format!("{} selected", self.chosen_on_sheets().len()),
            (selection, ..) => format!("{} selected", selection.len()),
        }
    }
}
