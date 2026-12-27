//! What stands once at the start of a board: its settings, limits, title and old net classes.

use std::sync::Arc;

use ecad_model::{
    ClassPattern, ClassSettings, Cover, Layer, Limits, NetClass, NetSettings, Nm, Point, SpecialWork, StackLayer, Title,
};

use super::covers::read_usual_cover;
use super::stackup::read_stackup;
use crate::Node;
use crate::notes::Notes;
use crate::project::Project;
use crate::values::{first_length, first_number, first_text, new_overbars, paper, point, read_title, shared_text};

#[derive(Default)]
pub(super) struct Header {
    pub thickness: Nm,
    pub title: Title,
    pub limits: Limits,
    pub stackup: Vec<StackLayer>,
    pub finish: Option<Arc<str>>,
    pub special: SpecialWork,
    pub cover: Cover,
    pub drill_origin: Option<Point>,
    pub grid_origin: Option<Point>,
}

impl Header {
    /// Gives the header, the project with what the board adds to it, and the nodes that are items.
    pub fn read<'a>(
        root: Node<'a>,
        project: Option<Project>,
        layers: &[Layer],
        notes: &mut Notes<'a>,
    ) -> (Self, Project, Vec<Node<'a>>) {
        let from_project = project.is_some();
        let mut project = project.unwrap_or_default();
        let mut header = Self {
            limits: std::mem::take(&mut project.limits),
            ..Default::default()
        };
        let mut items = Vec::new();
        for node in root.args() {
            match node.head() {
                b"layers" | b"net" | b"embedded_fonts" | b"drawings" | b"links" | b"no_connects" | b"host" => {}
                b"paper" | b"page" => header.title.paper = paper(node),
                b"general" => header.thickness = node.get("thickness").and_then(first_length).unwrap_or(0),
                b"title_block" => read_title(node, &mut header.title, notes),
                b"setup" => header.read_setup(node, &mut project.nets.classes[0].values, layers, notes),
                b"net_class" => {
                    if !from_project {
                        add_old_class(node, &mut project.nets);
                    }
                }
                // A copy of what the project says, for a board without one.
                b"property" => {
                    if let (Some(name), Some(value)) = (node.arg(0), node.arg(1)) {
                        let slot = project.variables.entry(shared_text(name));
                        slot.or_insert_with(|| shared_text(value));
                    }
                }
                b"variants" => {}
                b"embedded_files" | b"component_classes" => notes.left_out(node),
                _ => items.push(node),
            }
        }
        (header, project, items)
    }

    fn read_setup<'a>(
        &mut self,
        node: Node<'a>,
        default_class: &mut NetClass,
        layers: &[Layer],
        notes: &mut Notes<'a>,
    ) {
        for word in node.args() {
            if read_old_setting(word, &mut self.limits, default_class) {
                continue;
            }
            let limits = &mut self.limits;
            match word.head() {
                b"stackup" => {
                    let board = (&mut self.finish, &mut self.special);
                    self.stackup = read_stackup(word, layers, board, notes);
                }
                b"pad_to_mask_clearance" => limits.mask_margin = first_length(word).unwrap_or(0),
                b"solder_mask_min_width" => limits.mask_min_width = first_length(word).unwrap_or(0),
                b"pad_to_paste_clearance" => limits.paste_margin = first_length(word).unwrap_or(0),
                b"pad_to_paste_clearance_ratio" => limits.paste_ratio = first_number(word).unwrap_or(0.0),
                b"aux_axis_origin" => self.drill_origin = point(word).filter(|at| *at != Point::ZERO),
                b"grid_origin" => self.grid_origin = point(word).filter(|at| *at != Point::ZERO),
                // Until KiCad 8 it was a choice for the plot, about vias that are open.
                b"pcbplotparams" => {
                    if let Some(open) = word.get("viasonmask") {
                        self.cover.tented = [Some(!open.is_on()); 2];
                    }
                }
                // The settings that go with a board have it.
                b"zone_defaults" => {}
                b"allow_soldermask_bridges_in_footprints" => notes.left_out(word),
                name if is_for_new_items(name) || read_usual_cover(word, &mut self.cover) => {}
                _ => notes.unknown(word),
            }
        }
    }
}

/// Until KiCad 6 the board kept settings that are in the project now, which wins if it has them.
/// Says whether `word` is one of them.
fn read_old_setting(word: Node, limits: &mut Limits, default_class: &mut NetClass) -> bool {
    let slot = match word.head() {
        b"trace_clearance" => &mut default_class.clearance,
        b"via_size" => &mut default_class.via_size,
        b"via_drill" => &mut default_class.via_drill,
        b"clearance_min" => &mut limits.clearance,
        b"trace_min" => &mut limits.track_width,
        b"via_min_size" => &mut limits.via_size,
        b"via_min_annulus" => &mut limits.annular_ring,
        b"through_hole_min" | b"via_min_drill" => &mut limits.hole,
        b"hole_to_hole_min" => &mut limits.hole_to_hole,
        _ => return false,
    };
    *slot = slot.or_else(|| first_length(word));
    true
}

/// Sizes for new items, from before the project file had them.
fn is_for_new_items(name: &[u8]) -> bool {
    matches!(
        name,
        b"last_trace_width"
            | b"user_trace_width"
            | b"zone_clearance"
            | b"zone_45_only"
            | b"user_via"
            | b"uvia_size"
            | b"uvia_drill"
            | b"uvias_allowed"
            | b"uvia_min_size"
            | b"uvia_min_drill"
            | b"blind_buried_vias_allowed"
            | b"user_diff_pair"
            | b"edge_width"
            | b"segment_width"
            | b"pcb_text_width"
            | b"pcb_text_size"
            | b"mod_edge_width"
            | b"mod_text_size"
            | b"mod_text_width"
            | b"pad_size"
            | b"pad_drill"
            | b"visible_elements"
            | b"max_error"
            | b"filled_areas_thickness"
            | b"defaults"
    )
}

/// A net class in the board itself, as KiCad 5 had it.
fn add_old_class(node: Node, nets: &mut NetSettings) {
    let name = first_text(node);
    let value = |key: &str| node.get(key).and_then(first_length);
    let values = NetClass {
        name: name.clone(),
        clearance: value("clearance"),
        track_width: value("trace_width"),
        via_size: value("via_dia"),
        via_drill: value("via_drill"),
        pair_width: value("diff_pair_width"),
        pair_gap: value("diff_pair_gap"),
    };
    match nets.classes.iter_mut().find(|class| class.values.name == name) {
        Some(class) => class.values = values,
        None => nets.classes.push(ClassSettings {
            id: nets.classes.len() as u32,
            values,
            priority: nets.classes.len() as i64,
            ..Default::default()
        }),
    }
    for net in node.all("add_net").filter_map(|n| n.arg(0)) {
        nets.patterns.push(ClassPattern {
            pattern: new_overbars(&net.text()).into(),
            class: name.clone(),
        });
    }
}
