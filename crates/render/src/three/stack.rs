//! The board from top to bottom: how high every layer lies and what colour it is.

use ecad_model::*;

use crate::colour::{Colour, rgb};

/// What a layer is where the file says nothing, in millimetres: 35 um copper, 10 um mask.
const COPPER: f64 = 0.035;
const MASK: f64 = 0.01;
const BOARD: f64 = 1.6;
/// Copper on the wall of a plated hole, and solder paste as printed.
pub const PLATING: f64 = 0.025;
pub const PASTE: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sheet {
    Mask,
    /// Which of the copper layers this is, from the top.
    Copper(usize),
    Core,
    Prepreg,
}

/// One layer between two heights, in millimetres up from the middle of the laminate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slab {
    pub sheet: Sheet,
    pub top: f64,
    pub bottom: f64,
}

/// What covers bare copper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    Gold,
    Tin,
    Silver,
    Copper,
}

#[derive(Clone, Debug)]
pub struct Stack {
    /// From the top down, without gaps.
    pub slabs: Vec<Slab>,
    /// The board's layers of copper, from the top.
    pub copper: Vec<LayerId>,
    /// Mask and printing, top and bottom.
    pub mask: [Colour; 2],
    pub silk: [Colour; 2],
    pub finish: Finish,
}

/// A colour as fabrication names it, or as `#RRGGBB`. The last number is how much of what is below it hides.
fn named(colour: Option<&str>, plain: Colour) -> Colour {
    let Some(name) = colour else { return plain };
    if let Some(hex) = name.strip_prefix('#')
        && hex.len() >= 6
        && let Ok(v) = u32::from_str_radix(hex.get(..6).unwrap_or(""), 16)
    {
        return rgb(v);
    }
    rgb(match name.to_ascii_lowercase().as_str() {
        "green" => 0x0b5a33,
        "red" => 0x9c1a1e,
        "blue" => 0x0d3f8f,
        "purple" => 0x3c1468,
        "black" => 0x15171a,
        "white" => 0xe9ebea,
        "yellow" => 0xb99a12,
        _ => return plain,
    })
}

fn finish(name: Option<&str>) -> Finish {
    let name = name.unwrap_or_default().to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if has(&["hasl", "hal", "tin"]) {
        Finish::Tin
    } else if has(&["silver"]) {
        Finish::Silver
    } else if has(&["osp", "bare", "copper"]) {
        Finish::Copper
    } else {
        // Most boards are gilded, and so is one that does not say.
        Finish::Gold
    }
}

impl Stack {
    pub fn new(board: &Board) -> Self {
        let layer = |s: &StackLayer| board.layers.iter().find(|l| l.name == s.name);
        let colour = |kind: LayerKind, side: Side, plain: Colour| {
            let mut found = board
                .stackup
                .iter()
                .filter(|s| layer(s).is_some_and(|l| l.kind == kind && l.side == side));
            named(found.next().and_then(|s| s.colour.as_deref()), plain)
        };
        let both = |kind, plain| [Side::Top, Side::Bottom].map(|side| colour(kind, side, plain));
        let mask = both(LayerKind::Mask, rgb(0x0b5a33));
        let silk = both(LayerKind::Silk, rgb(0xf1f3f2));
        let copper: Vec<LayerId> = board.copper().collect();

        let mut slabs: Vec<(Sheet, f64)> = vec![];
        for s in board.stackup.iter() {
            let thick = to_mm(s.thickness).clamp(0.0, 100.0);
            let or = |plain: f64| if thick > 0.0 { thick } else { plain };
            match s.kind {
                StackKind::Copper(l) => {
                    if let Some(i) = copper.iter().position(|c| *c == l) {
                        slabs.push((Sheet::Copper(i), or(COPPER)));
                    }
                }
                StackKind::Core => slabs.push((Sheet::Core, thick)),
                StackKind::Prepreg => slabs.push((Sheet::Prepreg, thick)),
                StackKind::Finish if layer(s).is_some_and(|l| l.kind == LayerKind::Mask) => {
                    slabs.push((Sheet::Mask, or(MASK)));
                }
                StackKind::Finish => {}
            }
        }
        // A stack that misses copper, or has it out of order, says nothing about where the rest lies.
        let given = slabs
            .iter()
            .filter_map(|s| if let Sheet::Copper(i) = s.0 { Some(i) } else { None });
        if copper.is_empty() || !given.eq(0..copper.len()) {
            slabs = plain(copper.len(), to_mm(board.thickness));
        }
        // The middle of the laminate is the middle of space, so both faces are as far from it.
        let inner = |s: &(Sheet, f64)| matches!(s.0, Sheet::Core | Sheet::Prepreg);
        let first = slabs.iter().position(inner).unwrap_or(0);
        let last = slabs.iter().rposition(inner).unwrap_or(0);
        let above: f64 = slabs[..first].iter().map(|s| s.1).sum();
        let within: f64 = slabs[first..=last.min(slabs.len() - 1)].iter().map(|s| s.1).sum();
        let mut z = above + within / 2.0;
        let slabs = slabs
            .into_iter()
            .map(|(sheet, thick)| {
                let top = z;
                z -= thick;
                Slab { sheet, top, bottom: z }
            })
            .collect();
        Self {
            slabs,
            copper,
            mask,
            silk,
            finish: finish(board.finish.as_deref()),
        }
    }

    /// The top and bottom of a copper layer.
    pub fn copper_at(&self, i: usize) -> [f64; 2] {
        let found = self.slabs.iter().find(|s| s.sheet == Sheet::Copper(i));
        found.map_or([0.0; 2], |s| [s.top, s.bottom])
    }

    /// The top and bottom of the bare laminate, without outer copper and mask.
    pub fn laminate(&self) -> [f64; 2] {
        let mut inner = self
            .slabs
            .iter()
            .filter(|s| matches!(s.sheet, Sheet::Core | Sheet::Prepreg));
        let top = inner.next().map_or(0.0, |s| s.top);
        [top, inner.next_back().map_or(-top, |s| s.bottom)]
    }

    /// Where parts stand: on the outer copper of either side.
    pub fn lands(&self) -> [f64; 2] {
        if self.copper.is_empty() {
            return self.faces();
        }
        [self.copper_at(0)[0], self.copper_at(self.copper.len() - 1)[1]]
    }

    /// The faces of the board where there is copper under the mask.
    pub fn faces(&self) -> [f64; 2] {
        let of = |s: Option<&Slab>, f: fn(&Slab) -> f64| s.map_or(0.0, f);
        [of(self.slabs.first(), |s| s.top), of(self.slabs.last(), |s| s.bottom)]
    }

    pub fn thickness(&self) -> f64 {
        let [a, b] = self.faces();
        a - b
    }
}

/// An even stack for a board that has none in its file.
fn plain(copper: usize, thickness: f64) -> Vec<(Sheet, f64)> {
    let whole = if thickness > 0.05 { thickness } else { BOARD };
    let n = copper.max(1);
    let gaps = copper.saturating_sub(1).max(1);
    let gap = ((whole - 2.0 * MASK - copper as f64 * COPPER) / gaps as f64).max(0.005);
    let mut out = vec![(Sheet::Mask, MASK)];
    for i in 0..n {
        if copper > 0 {
            out.push((Sheet::Copper(i), COPPER));
        }
        if i < gaps {
            // Cores have copper on both sides, so they and the sheets that glue them take turns.
            let core = if gaps % 2 == 1 {
                i % 2 == gaps / 2 % 2
            } else {
                i % 2 == 1
            };
            out.push((if core { Sheet::Core } else { Sheet::Prepreg }, gap));
        }
    }
    out.push((Sheet::Mask, MASK));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn board(copper: usize) -> Board {
        let layer = |(i, side)| Layer {
            name: format!("L{i}").into(),
            title: None,
            kind: LayerKind::Copper(CopperUse::Signal),
            side,
        };
        let sides = (0..copper).map(|i| {
            let side = if i == 0 {
                Side::Top
            } else if i + 1 == copper {
                Side::Bottom
            } else {
                Side::Inner
            };
            (i, side)
        });
        Board {
            thickness: MM * 8 / 5,
            layers: Arc::new(sides.map(layer).collect()),
            ..Default::default()
        }
    }

    #[test]
    fn a_board_without_a_stack_is_as_thick_as_it_says() {
        for n in [1, 2, 4, 6, 7, 32] {
            let s = Stack::new(&board(n));
            assert!((s.thickness() - 1.6).abs() < 1e-9, "{n}");
            assert_eq!(s.copper.len(), n);
            let [top, bottom] = s.laminate();
            if n > 1 {
                assert!((top + bottom).abs() < 1e-9);
                assert!((s.copper_at(0)[1] - top).abs() < 1e-9 && (s.copper_at(n - 1)[0] - bottom).abs() < 1e-9);
            }
            assert!(s.slabs.windows(2).all(|w| w[0].bottom == w[1].top));
        }
        assert_eq!(Stack::new(&board(4)).slabs[4].sheet, Sheet::Core);
    }

    #[test]
    fn a_stack_from_the_file_is_kept() {
        let mut b = board(2);
        let of = |name: &str, kind, thickness, colour: Option<&str>| StackLayer {
            name: name.into(),
            kind,
            thickness,
            material: None,
            colour: colour.map(Into::into),
            permittivity: None,
            loss_tangent: None,
            roughness: None,
        };
        b.stackup = Arc::new(vec![
            of("L0", StackKind::Copper(LayerId(0)), 70_000, None),
            of("d", StackKind::Core, 700_000, None),
            of("e", StackKind::Prepreg, 100_000, None),
            of("L1", StackKind::Copper(LayerId(1)), 35_000, None),
        ]);
        b.finish = Some("Lead free HASL".into());
        let s = Stack::new(&b);
        assert!((s.copper_at(0)[0] - 0.47).abs() < 1e-12 && (s.copper_at(0)[1] - 0.4).abs() < 1e-12);
        assert!((s.copper_at(1)[1] + 0.435).abs() < 1e-12);
        assert_eq!(s.finish, Finish::Tin);
        // Without its second copper layer the stack is of no use.
        b.stackup = Arc::new(b.stackup[..3].to_vec());
        assert!((Stack::new(&b).thickness() - 1.6).abs() < 1e-9);
    }

    #[test]
    fn colours_by_name_and_number() {
        let plain = rgb(1);
        assert_eq!(named(Some("Blue"), plain), rgb(0x0d3f8f));
        assert_eq!(named(Some("#336699FF"), plain), rgb(0x336699));
        assert_eq!(named(Some("Not specified"), plain), plain);
        assert_eq!(named(Some("#é6699"), plain), plain);
    }
}
