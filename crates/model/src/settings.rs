//! What a project asks of a board, beyond what [`Board`](crate::Board) itself holds: its custom
//! rules, how strict its checks are, and settings of single pads, vias and footprints.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use crate::{LayerId, LibraryFootprints, Nm, Point, Source, TeardropSetup};

/// How much a broken rule matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
    Ignore,
    /// Found, but the project accepts it.
    Excluded,
    Warning,
    Error,
}

/// How bad the project says each kind of finding is, and the findings it accepts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckSettings {
    /// By the kind of finding, in KiCad's words. Kinds that are not here have their usual one.
    pub severities: HashMap<Arc<str>, Severity>,
    pub exclusions: Vec<Exclusion>,
}

/// Something the checks find that the user has accepted.
#[derive(Clone, Debug, PartialEq)]
pub struct Exclusion {
    /// What kind of finding, in KiCad's words, such as `clearance`.
    pub kind: Arc<str>,
    pub at: Point,
    pub layer: Option<LayerId>,
    /// The one or two items it is about.
    pub items: Vec<Whose>,
    /// On a schematic, what else tells it from others: the paths of the uses of the sheets as KiCad has them, and
    /// before those the text it is about, if that is a part of the item. Nothing on a board, or where an older project
    /// does not say.
    pub told: Arc<str>,
    /// Why it is accepted.
    pub comment: Arc<str>,
    /// How the project file says it, if it is from there.
    pub written: Option<Arc<str>>,
}

impl Exclusion {
    /// Whether it accepts the same as another, whatever the reasons.
    pub fn accepts_same(&self, other: &Self) -> bool {
        let what = |e: &Self| (e.kind.clone(), e.at, e.told.clone());
        what(self) == what(other) && self.items == other.items
    }
}

/// Something on a board or a sheet by where it is from. Copies of a part share the numbers of their pads, so the part
/// counts too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Whose {
    /// The place of its sheet in [`Schematic::sheets`](crate::Schematic::sheets).
    pub sheet: u32,
    /// The part it is in, for a pad or a pin.
    pub part: Source,
    /// For a pin its place among those of its [`SymbolDef`](crate::SymbolDef) or its sheet. `None` for something that is
    /// not there.
    pub src: Source,
}

/// Limits for the whole board that [`Limits`](crate::Limits) has no place for. `None` means the
/// file does not say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MoreLimits {
    pub connection_width: Option<Nm>,
    pub micro_via_size: Option<Nm>,
    pub micro_via_drill: Option<Nm>,
    pub silk_clearance: Option<Nm>,
    pub text_height: Option<Nm>,
    pub text_thickness: Option<Nm>,
    pub mask_to_copper: Option<Nm>,
    /// How many spokes must join a pad to its zone.
    pub spokes: Option<i64>,
    /// Whether the height of a via counts towards the length of a net.
    pub count_via_height: Option<bool>,
}

/// What a net class has beyond [`NetClass`](crate::NetClass).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MicroViaClass {
    pub size: Option<Nm>,
    pub drill: Option<Nm>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PadDetails {
    /// From the pad to the chip inside the part.
    pub die_length: Nm,
    pub unused_rings: UnusedRings,
    /// The file gives it a width or a height of nothing or less, which reading it made up for.
    pub has_no_size: bool,
}

/// What becomes of a pad's copper on layers where nothing joins it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UnusedRings {
    #[default]
    Keep,
    Remove,
    /// Only the outer layers always have it.
    KeepEnds,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FootprintDetails {
    pub no_courtyard: bool,
    pub mask_bridges: bool,
    pub classes: Vec<Arc<str>>,
    /// It names its copper layers, and does not take as many as the board has.
    pub has_own_layers: bool,
}

/// Gives a component class to every part that fits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassRule {
    pub class: Arc<str>,
    /// In the language of custom rules, where `A` is the part. All parts fit an empty one.
    pub condition: Arc<str>,
}

/// Something in the board's file on a copper layer that the board does not have. Of these only vias are
/// on the [`Board`](crate::Board) as well.
#[derive(Clone, Debug, PartialEq)]
pub struct Stray {
    /// In a word or two, such as `track`.
    pub what: Arc<str>,
    pub layer: Arc<str>,
    /// Relative to its footprint, if it is in one.
    pub at: Point,
    pub footprint: Source,
    pub src: Source,
}

/// What a net class asks of its tracks, by the name of a profile in the project.
#[derive(Clone, Debug, PartialEq)]
pub struct TuningProfile {
    pub class: Arc<str>,
    pub name: Arc<str>,
    /// The project has a profile of this name.
    pub is_known: bool,
    /// The profile says how wide tracks are.
    pub has_widths: bool,
    /// What it says for each layer.
    pub layers: Vec<ProfileLayer>,
    /// Attoseconds a millimetre along a via, when the profile tunes in time.
    pub via_delay: i64,
}

/// What a tuning profile says for one layer, from the impedance it was worked out for. Zero where it says nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileLayer {
    /// The fixed name of the layer, such as `F.Cu`.
    pub name: Arc<str>,
    pub width: Nm,
    /// Between the two tracks of a pair.
    pub gap: Nm,
    /// Attoseconds a millimetre, when the profile tunes in time.
    pub delay: i64,
}

/// Settings of single items are found by the item's [`Source`]. An item that is not listed, or that
/// was made in the app, has the usual ones.
#[derive(Clone, Debug, Default)]
pub struct DesignSettings {
    /// The project's own rules, as written in its `.kicad_dru` file.
    pub custom_rules: Option<Arc<str>>,
    /// Counts where the board has none of its own.
    pub checks: CheckSettings,
    pub limits: MoreLimits,
    /// By the name of the net class.
    pub micro_vias: HashMap<Arc<str>, MicroViaClass>,
    /// One opening in the solder mask may join pads of one footprint.
    pub mask_bridges_in_footprints: bool,
    pub class_rules: Vec<ClassRule>,
    /// Fillets may add copper in the inner corners of an area, a little outside its outline.
    pub fillets_go_outside: bool,
    /// Moves the grid of every hatched area on a layer that does not say so itself.
    pub hatch_offsets: BTreeMap<LayerId, Point>,
    pub pads: HashMap<u32, PadDetails>,
    pub footprints: HashMap<u32, FootprintDetails>,
    /// The names of the groups an item is in, the closest first.
    pub groups: HashMap<u32, Vec<Arc<str>>>,
    /// Tracks that are bent to give their net its length.
    pub tuned: HashSet<u32>,
    pub strays: Vec<Stray>,
    pub tuning_profiles: Vec<TuningProfile>,
    /// What new teardrops get, from the board setup.
    pub teardrops: TeardropSetup,
    /// `None` until the libraries are read, which is not part of reading the settings.
    pub library_footprints: Option<Arc<LibraryFootprints>>,
}
