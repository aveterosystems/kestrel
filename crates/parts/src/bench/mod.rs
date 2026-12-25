//! A part by itself, to look at before it is used: its symbol on a sheet of its own, and its footprint on a small
//! board with its 3D model.
//!
//! Pins that are joined, such as the hidden supply pins that KiCad's libraries stack in one place, are one net on
//! both, so that pointing at any of them can light all of them everywhere.
//!
//! - `sheet`: the units of the symbol side by side, and which of its pins are joined
//! - `board`: the footprint on its small board

mod board;
mod sheet;

use std::sync::Arc;

use ecad_model::{Board, Footprint, NetId, Rect, Schematic, ShapeKind, SymbolDef};
use ecad_nets::Nets;

pub use board::{BOARD_MARGIN, body_size};

/// A part by itself.
#[derive(Clone, Debug, Default)]
pub struct Bench {
    pub board: Board,
    pub schematic: Schematic,
    pub nets: Arc<Nets>,
    /// The nets of `board` from the second on, as the first is that of no net.
    pub joined: Vec<Joined>,
}

/// Pins that are joined, or a pad that has no pin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joined {
    /// The names of the pins, without the unnamed ones.
    pub names: Vec<Arc<str>>,
    /// The numbers of the pins, or of the pad.
    pub numbers: Vec<Arc<str>>,
    /// The net in the schematic. `None` for a pad without a pin.
    pub on_sheet: Option<ecad_nets::Net>,
    pub has_pad: bool,
}

impl Bench {
    /// `footprint` has the layers of [`plain_layers`](crate::plain_layers).
    pub fn new(symbol: Option<&SymbolDef>, footprint: Option<&Footprint>) -> Self {
        let schematic = symbol.map(sheet::schematic).unwrap_or_default();
        let nets = Arc::new(Nets::build(&schematic));
        let mut joined = sheet::joined_pins(&schematic, &nets);
        let board = footprint
            .map(|footprint| board::board(footprint, &mut joined))
            .unwrap_or_default();
        Self {
            board,
            schematic,
            nets,
            joined,
        }
    }

    /// The pins that a net of the schematic joins.
    pub fn of_sheet_net(&self, net: ecad_nets::Net) -> Option<usize> {
        self.joined.iter().position(|joined| joined.on_sheet == Some(net))
    }

    /// The pins or the pad on a net of the board.
    pub fn of_board_net(&self, net: NetId) -> Option<usize> {
        (net.0 as usize).checked_sub(1).filter(|at| *at < self.joined.len())
    }

    /// The net of the board that some joined pins are on.
    pub fn board_net(&self, joined: usize) -> NetId {
        NetId(joined as u32 + 1)
    }
}

impl Joined {
    /// What is said of them, such as `Pins 1, 8: GND`.
    pub fn text(&self) -> String {
        const SHOWN: usize = 8;
        let mut numbers = self.numbers[..self.numbers.len().min(SHOWN)].join(", ");
        if self.numbers.len() > SHOWN {
            numbers += &format!(" and {} more", self.numbers.len() - SHOWN);
        }
        if self.on_sheet.is_none() {
            return format!("Pad {numbers}, not on the symbol");
        }
        let pins = if self.numbers.len() == 1 { "Pin" } else { "Pins" };
        let names = self.names.join(", ");
        let colon = if names.is_empty() { "" } else { ": " };
        let pad = if self.has_pad { "" } else { ", without a pad" };
        format!("{pins} {numbers}{colon}{names}{pad}")
    }
}

/// The box around a shape, without the width of its line.
fn extent(kind: &ShapeKind) -> Rect {
    let mut area = Rect::EMPTY;
    kind.clone().each_point(|point| area.add(*point));
    match kind {
        ShapeKind::Circle { radius, .. } => area.grown(*radius),
        _ => area,
    }
}

#[cfg(test)]
mod tests {
    use ecad_model::{Point, mm};
    use ecad_nets::Item;

    use super::*;
    use crate::plain_layers;

    const SYMBOL: &str = r#"(kicad_symbol_lib (version 20251024)
      (symbol "DUAL" (property "Reference" "U")
        (symbol "DUAL_1_1" (pin input line (at -5 0 0) (length 2) (name "A") (number "1")))
        (symbol "DUAL_2_1" (pin input line (at -5 0 0) (length 2) (name "~") (number "2")))
        (symbol "DUAL_3_1" (pin power_in line (at 0 5 270) (length 2) (name "GND") (number "4"))
          (pin passive line (at 0 5 270) (length 2) (hide yes) (name "GND") (number "5"))
          (pin passive line (at 0 -5 90) (length 2) (name "V") (number "8")))))"#;
    const FOOTPRINT: &str = r#"(footprint "F" (version 20241229) (layer "F.Cu")
      (fp_line (start -1 -2) (end 1 2) (stroke (width 0.1) (type solid)) (layer "F.Fab"))
      (pad "1" smd rect (at -3 0) (size 2 1) (layers "F.Cu")) (pad "2" smd rect (at -3 2) (size 2 1) (layers "F.Cu"))
      (pad "4" smd rect (at 3 0) (size 2 1) (layers "F.Cu")) (pad "5" smd rect (at 3 2) (size 2 1) (layers "F.Cu"))
      (pad "9" smd rect (at 0 0) (size 2 1) (layers "F.Cu")))"#;

    #[test]
    fn stacked_pins_are_one_net_on_the_sheet_and_the_board() {
        let symbols = ecad_kicad::parse_symbols(SYMBOL.into(), "l.kicad_sym".as_ref())
            .unwrap()
            .symbols;
        let read = ecad_kicad::parse_footprint(FOOTPRINT.into(), "F.kicad_mod".as_ref(), &plain_layers()).unwrap();
        let bench = Bench::new(Some(&symbols[0]), Some(&read.footprint));
        let texts: Vec<_> = bench.joined.iter().map(Joined::text).collect();
        let wanted = [
            "Pin 1: A",
            "Pin 2",
            "Pins 4, 5: GND",
            "Pin 8: V, without a pad",
            "Pad 9, not on the symbol",
        ];
        assert_eq!(texts, wanted);
        let pads = &bench.board.footprints[0].pads;
        assert_eq!(pads.iter().map(|pad| pad.net.0).collect::<Vec<_>>(), [1, 2, 3, 3, 5]);
        assert_eq!(bench.of_board_net(pads[2].net), Some(2));
        assert_eq!(bench.of_board_net(NetId::NONE), None);
        assert_eq!(bench.board_net(2), pads[3].net);
        let pin = bench.nets.net(0, Item::Pin(2, 1)).unwrap();
        assert_eq!(bench.of_sheet_net(pin), Some(2));
        // The units stand beside and below each other.
        let at: Vec<_> = bench.schematic.sheets[0]
            .symbols
            .iter()
            .map(|symbol| symbol.place.at)
            .collect();
        assert!(at[0].x < at[1].x && at[0].y == at[1].y && at[2].y > at[0].y, "{at:?}");
        assert_eq!(body_size(&read.footprint), (mm(2.0), mm(4.0)));
        let outline = extent(&bench.board.shapes[0].kind);
        assert_eq!((outline.min, outline.max), (Point::mm(-4.9, -2.9), Point::mm(4.9, 3.4)));
    }

    #[test]
    fn a_part_can_lack_its_symbol_or_its_footprint() {
        let none = Bench::new(None, None);
        assert!(none.joined.is_empty() && none.board.footprints.is_empty());
        let bare = Bench::new(Some(&SymbolDef::default()), None);
        assert!(bare.joined.is_empty() && bare.schematic.sheets.len() == 1);
    }
}
