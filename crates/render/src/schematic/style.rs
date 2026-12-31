//! How sheets are drawn, whatever their files hold.

use std::collections::BTreeMap;
use std::sync::Arc;

use ecad_model::{NetSettings, Nm};
use ecad_nets::Item;

use super::{Lettering, SymbolStyle};

/// What the user chooses about the drawing of every sheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetStyle {
    /// What its texts are drawn with.
    pub lettering: Lettering,
    /// Which way its resistors and the like are drawn.
    pub symbols: SymbolStyle,
    /// The design variant it is drawn as. `None` draws the design as it is.
    pub variant: Option<Arc<str>>,
    /// What gives nets the colours that their wires are drawn in. `None` draws them all alike.
    pub net_colours: Option<Arc<NetSettings>>,
    /// Supplies and grounds have colours of their own and stronger wires, unless `net_colours` gives them others.
    pub power: bool,
    /// Labels say where on the other sheets their net goes on.
    pub elsewhere: bool,
    /// What the rules ask of differential pairs, to stand beside their wires. `None` leaves it out.
    pub pairs: Option<PairRules>,
    /// What a simulation found at nets, such as `4.95 V`, by the name of the net, to stand beside
    /// one of its wires on each sheet.
    pub readings: Option<Arc<BTreeMap<Arc<str>, String>>>,
    /// What of the sheets is plotted, in the colours of the traces.
    pub plotted: Arc<Plotted>,
}

/// The nets whose voltage and the pins whose current are plotted, with the red, green and blue of their traces.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plotted {
    pub nets: BTreeMap<Arc<str>, [u8; 3]>,
    /// By the use of the sheet and the pin on it.
    pub pins: BTreeMap<(u32, Item), [u8; 3]>,
}

/// What the rules ask of differential pairs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PairRules {
    /// Lengths are written in mils, and not in millimetres.
    pub in_mils: bool,
    pub of: Arc<Vec<PairRule>>,
}

/// What the rules ask of one differential pair.
#[derive(Clone, Debug, PartialEq)]
pub struct PairRule {
    /// The names of its nets.
    pub nets: [Arc<str>; 2],
    /// That of their net class.
    pub class: Arc<str>,
    /// How wide its tracks are.
    pub width: Option<Nm>,
    /// How far they are apart.
    pub gap: Option<Nm>,
}
