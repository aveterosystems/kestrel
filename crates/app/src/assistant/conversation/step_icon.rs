//! The icon of a tool, by what it is for, so that a list of steps can be read at a glance.

use crate::widgets::icons;

pub(super) fn step_icon(tool: &str) -> &'static str {
    match tool {
        "search" => icons::GLOBE,
        "read_document" | "read_guide" => icons::DOCUMENT,
        "find" | "find_parts" => icons::SEARCH,
        "look_at" | "ask_reviewer" => icons::EYE,
        "measure" => icons::tool("measure"),
        "run_checks" => icons::CHECK,
        "simulate" | "set_loads" => icons::RUN,
        "read_nets" | "read_copper" | "set_net_class" | "set_net_colours" => icons::tool("wholenet"),
        "read_parts" | "place_parts" | "try_places" | "move_parts" | "make_footprint" => icons::tool("part"),
        "read_symbols" | "make_symbol" => icons::tool("symbol"),
        "make_model" | "make_models" => icons::action("d3", true),
        "draw_circuit" | "set_fields" => icons::tool("wire"),
        "draw_block_diagram" => icons::tool("placeblock"),
        "route_nets" | "draw_tracks" | "match_lengths" | "smooth_tracks" | "tidy_tracks" | "round_corners" => {
            icons::tool("route")
        }
        "fan_out" => icons::tool("fanout"),
        "add_pad_vias" | "stitch" | "add_teardrops" => icons::tool("via"),
        "shield" => icons::tool("shield"),
        "add_area" | "set_area" | "add_supply_areas" | "add_thermal_spokes" => icons::tool("zone"),
        "set_outline" => icons::tool("outline"),
        "set_layers" | "read_setup" => icons::tool("onlayer"),
        "place_names" => icons::tool("text"),
        "repeat_layout" => icons::tool("similar"),
        "read_layout_needs" | "set_layout_needs" => icons::tool("rulearea"),
        "update_board" => icons::CLEAR,
        "undo_action" | "discard_draft" => icons::action("rotate", true),
        "unroute" | "remove_area" | "remove_teardrops" | "remove_from_sheet" | "remove_from_board" => {
            icons::action("delete", true)
        }
        "overview" => icons::TABLE,
        _ => icons::DOTS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::tools::names;

    #[test]
    fn every_tool_has_one() {
        let without: Vec<_> = names()
            .into_iter()
            .filter(|name| step_icon(name) == icons::DOTS)
            .collect();
        assert!(without.is_empty(), "{without:?}");
    }
}
