//! A printed circuit board.
//!
//! `layers` and `nets` are what the rest refers to, and `net_settings` what the project says about nets. `tracks`, `zones`, `footprints` with their
//! `pads`, and `drawings` are what is on it.

mod covers;
mod dimensions;
mod drawings;
mod footprints;
mod layers;
mod limits;
mod machining;
mod net_routing;
mod net_settings;
mod nets;
mod opposites;
mod pads;
mod pours;
mod signal_checks;
mod spans;
mod teardrops;
mod test_points;
mod tracks;
mod via_rules;
mod zones;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use crate::{Nm, Point, Source};

pub use covers::*;
pub use dimensions::*;
pub use drawings::*;
pub use footprints::*;
pub use layers::*;
pub use limits::*;
pub use machining::*;
pub use net_routing::*;
pub use net_settings::*;
pub use nets::*;
pub use pads::*;
pub use pours::*;
pub use signal_checks::*;
pub use spans::*;
pub use teardrops::*;
pub use test_points::*;
pub use tracks::*;
pub use via_rules::*;
pub use zones::*;

/// A whole board. Cloning shares every list, and changing one through `Arc::make_mut` copies that list alone.
#[derive(Clone, Debug, Default)]
pub struct Board {
    pub thickness: Nm,
    pub title: Title,
    /// What `${NAME}` stands for in this project, in texts.
    pub variables: Arc<HashMap<Arc<str>, Arc<str>>>,
    pub layers: Arc<Vec<Layer>>,
    /// Empty when the file has no physical stack.
    pub stackup: Arc<Vec<StackLayer>>,
    /// The layers that vias may run between, with that of plain vias among them. Empty when nobody has said, and then
    /// they may run between any. KiCad's files have no place for it.
    pub spans: Arc<Vec<ViaSpan>>,
    /// Checks of return paths and crosstalk. KiCad's files have no place for them either.
    pub signal_checks: Arc<SignalChecks>,
    /// Checks that probes can test the board. KiCad's files have no place for them either.
    pub test_points: Arc<TestPointChecks>,
    /// What vias of each kind get and may be. KiCad's files have no place for it either.
    pub via_rules: Arc<ViaRules>,
    /// How the tracks of a net are to run, by the name of the net. KiCad's files have no place for it either.
    pub net_routing: Arc<BTreeMap<Arc<str>, NetRouting>>,
    /// What documents and the user say of the needs of the layout, as the project's own file has it: `ecad_needs` reads
    /// it. KiCad's files have no place for it either.
    pub layout_needs: Option<Arc<str>>,
    /// What feeds the nets, what parts take from them and the heat they give off, as `ecad_sim::Loads` reads it. It is
    /// kept beside the project with the rest of the simulation setup.
    pub loads: Option<Arc<str>>,
    /// The text of the project's rule file, as some of it is about single nets. Where it is `None` the one in the
    /// project's settings counts.
    pub custom_rules: Option<Arc<str>>,
    /// How bad each kind of finding is and which are accepted. Where it is `None` what the project's settings say
    /// counts.
    pub check_settings: Option<Arc<crate::CheckSettings>>,
    /// What covers bare copper, such as "ENIG", as the maker is told.
    pub finish: Option<Arc<str>>,
    pub special: SpecialWork,
    pub limits: Arc<Limits>,
    /// How the holes of vias are closed that do not say it themselves.
    pub cover: Cover,
    /// The place that files for making the board are measured from, if one was chosen.
    pub drill_origin: Option<Point>,
    /// Where the grid starts, if that isn't the corner of the page.
    pub grid_origin: Option<Point>,
    /// What the project says about nets. The two lists below follow from it.
    pub net_settings: Arc<NetSettings>,
    /// The classes of the project, then those made of several for nets that are in more than one.
    pub classes: Arc<Vec<NetClass>>,
    pub nets: Arc<Vec<Net>>,
    pub tracks: Arc<Vec<Track>>,
    pub vias: Arc<Vec<Via>>,
    pub zones: Arc<Vec<Arc<Zone>>>,
    pub footprints: Arc<Vec<Arc<Footprint>>>,
    pub shapes: Arc<Vec<Shape>>,
    pub texts: Arc<Vec<Text>>,
    /// What the dimensions among the drawings and texts measure, by their `src`. KiCad 5 did not keep it, and those
    /// inside a part are not here.
    pub dimensions: Arc<BTreeMap<u32, Dimension>>,
    pub groups: Arc<Vec<Group>>,
    /// What each thing made in the app is a copy of, if of anything. It has the number [`MADE`] plus
    /// its place here as its `src`.
    pub made: Arc<Vec<Source>>,
    /// Drawings and texts that are locked, by `src`, as they have no field for it.
    pub locked: Arc<HashSet<u32>>,
    /// Texts in footprints that may turn upside down with the part, by `src`. The others stay readable.
    pub free_texts: Arc<HashSet<u32>>,
    /// Markings: the texts that this program wrote by itself, by `src`, each with its uuid. That is marked with
    /// [`MARKING_TAG`] and says what the text is about, as KiCad keeps uuids. All other texts are the user's.
    pub markings: Arc<BTreeMap<u32, u128>>,
    /// The design variants, and how its parts differ in them.
    pub variants: crate::Variants,
}

/// The first 48 bits of the uuid of a [marking](Board::markings), which are the letters of "legend".
pub const MARKING_TAG: u128 = 0x6c65_6765_6e64;

/// Whether a uuid is that of a marking.
pub fn is_marking(uuid: u128) -> bool {
    uuid >> 80 == MARKING_TAG
}

/// A `src` from here up is of something made in the app, see [`Board::made`].
pub const MADE: u32 = 1 << 31;

impl Board {
    /// The `src` of everything that stands on the board by itself.
    pub fn numbers(&self) -> impl Iterator<Item = u32> {
        let copper = self.tracks.iter().map(|t| t.src).chain(self.vias.iter().map(|v| v.src));
        let areas = self.zones.iter().map(|z| z.src);
        let parts = self.footprints.iter().map(|f| f.src);
        let drawn = self
            .shapes
            .iter()
            .map(|s| s.src)
            .chain(self.texts.iter().map(|t| t.src));
        copper.chain(areas).chain(parts).chain(drawn).flatten()
    }

    /// The place in the file that something is from, or was copied from.
    pub fn origin(&self, src: Source) -> Source {
        match src?.checked_sub(MADE) {
            Some(n) => *self.made.get(n as usize)?,
            None => src,
        }
    }

    /// The layer with this fixed name, such as `F.Cu`.
    pub fn layer(&self, name: &str) -> Option<LayerId> {
        self.layers
            .iter()
            .position(|l| &*l.name == name)
            .map(|i| LayerId(i as u8))
    }

    /// Whether there is anything to look at.
    pub fn is_drawn(&self) -> bool {
        !(self.footprints.is_empty() && self.tracks.is_empty() && self.shapes.is_empty() && self.zones.is_empty())
    }

    /// Copper layers from top to bottom, which is the order they have in `layers`.
    pub fn copper(&self) -> impl Iterator<Item = LayerId> + '_ {
        self.layers
            .iter()
            .enumerate()
            .filter(|(_, l)| matches!(l.kind, LayerKind::Copper(_)))
            .map(|(i, _)| LayerId(i as u8))
    }

    /// Whether a net is one that KiCad makes up for a pin that is joined to nothing.
    pub fn is_unconnected(&self, net: NetId) -> bool {
        let name = self.nets.get(net.0 as usize).map_or("", |net| &net.name);
        name.rsplit('/')
            .next()
            .is_some_and(|name| name.starts_with("unconnected-("))
    }

    /// Whether a pad is for a pin that may be joined to anything, and is not joined to anything yet.
    pub fn is_free(&self, pad: &Pad) -> bool {
        &*pad.pin_type == "free" && self.is_unconnected(pad.net)
    }

    /// The net with exactly this name.
    pub fn net(&self, name: &str) -> Option<NetId> {
        self.nets.iter().position(|n| &*n.name == name).map(|i| NetId(i as u32))
    }
}

/// What the title block says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Title {
    pub title: Arc<str>,
    pub date: Arc<str>,
    pub revision: Arc<str>,
    pub company: Arc<str>,
    pub comments: Vec<Arc<str>>,
    /// The page size as written, such as `A4`.
    pub paper: Arc<str>,
}

/// Items that move together.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: Arc<str>,
    /// Things on the board and other groups, by their `src`.
    pub members: Vec<u32>,
    /// There is more in it than the model holds, such as an image.
    pub has_more: bool,
    /// Locked as a whole, whatever its members say.
    pub locked: bool,
    pub src: Source,
    /// For tracks made by a generator, such as those that give a net its length, what it keeps of its own, as
    /// KiCad writes it. Only for groups made here: one that was read keeps its text in the file.
    pub generated: Option<Arc<str>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clone_is_a_snapshot() {
        let mut board = Board {
            nets: Arc::new(vec![Net::default()]),
            ..Default::default()
        };
        let before = board.clone();
        assert!(Arc::ptr_eq(&board.nets, &before.nets));
        Arc::make_mut(&mut board.nets).push(Net {
            name: "GND".into(),
            class: 0,
        });
        assert_eq!((board.nets.len(), before.nets.len()), (2, 1));
        assert!(Arc::ptr_eq(&board.tracks, &before.tracks));
    }
}
