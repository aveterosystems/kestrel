//! The newest file formats this crate knows, from KiCad 10.0.

pub const BOARD_VERSION: u32 = 20260206;
pub const SCHEMATIC_VERSION: u32 = 20260306;
pub const SYMBOLS_VERSION: u32 = 20251024;
pub const WORKSHEET_VERSION: u32 = 20231118;
pub const RULES_VERSION: u32 = 20200610;
pub const TABLE_VERSION: u32 = 7;

/// The newest version this crate knows of the kind of file that starts with `head`.
pub(crate) fn known_version(head: &[u8]) -> Option<u32> {
    Some(match head {
        b"kicad_pcb" | b"footprint" | b"module" => BOARD_VERSION,
        b"kicad_sch" => SCHEMATIC_VERSION,
        b"kicad_symbol_lib" => SYMBOLS_VERSION,
        b"kicad_wks" | b"page_layout" | b"drawing_sheet" => WORKSHEET_VERSION,
        b"version" => RULES_VERSION,
        b"sym_lib_table" | b"fp_lib_table" | b"design_block_lib_table" => TABLE_VERSION,
        _ => return None,
    })
}
