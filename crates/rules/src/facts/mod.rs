//! What the rules need to know about a board, worked out once and shared by all threads.
//!
//! - `limits`: the limits for the whole board, with KiCad's own where the project says nothing
//! - `classes`: what each net class asks for, with the class each value came from
//! - `component_classes`: those of each part
//! - `pairs`: which nets are the two halves of a differential pair
//! - `areas`: rule areas and zones, as rules name them
//! - `board_edge`: what is board and what is not
//! - `courtyards`: the space each footprint keeps for itself
//! - `paths`: what lies between two pads of a net
//! - `ties`: which nets the copper of a net tie may touch
//! - `delays`: how long a signal takes along tracks and vias

mod areas;
mod board_edge;
mod classes;
mod component_classes;
mod courtyards;
mod delays;
mod limits;
mod pairs;
mod paths;
mod ties;

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

use ecad_model::{
    Board, CheckSettings, DesignSettings, Footprint, FootprintDetails, LayerId, LayerKind, LayerSet, NetId, Side, Text,
};

use crate::Item;
use crate::expression::matches_wildcard;
use crate::shape::{self, DrawText, Outline, Strokes};
pub(crate) use areas::AreaFacts;
pub use board_edge::{BoardEdge, EdgeFault};
pub use classes::usual_class;
pub(crate) use classes::{ClassFacts, Given};
pub use courtyards::Courtyards;
pub(crate) use limits::BoardLimits;
pub use limits::limits_in_force;
pub use pairs::{Pair, all as pairs};
use paths::Paths;
pub(crate) use paths::is_pad_meant;
use ties::Ties;

pub(crate) struct Facts {
    pub board: Board,
    pub settings: Arc<DesignSettings>,
    pub draw_text: DrawText,
    pub limits: BoardLimits,
    pub areas: Vec<AreaFacts>,
    classes: Vec<ClassFacts>,
    assignments: Vec<component_classes::Assignment>,
    component_classes: Vec<OnceLock<Vec<Arc<str>>>>,
    pairs: Vec<Option<Pair>>,
    /// Places of footprints by their address, which stays the same as long as the board is kept.
    footprints: HashMap<usize, usize>,
    courtyards: Vec<Arc<OnceLock<Courtyards>>>,
    ties: Vec<OnceLock<Ties>>,
    paths: Paths,
    /// Rules name the same few layers over and over.
    layer_names: RwLock<HashMap<Box<str>, LayerSet>>,
    nets_in_lower_case: OnceLock<HashMap<String, Vec<u32>>>,
}

impl Facts {
    /// `before` are those of an earlier state of the board, of which some still hold.
    pub fn new(board: &Board, settings: Arc<DesignSettings>, draw_text: DrawText, before: Option<&Self>) -> Self {
        let address = |f: &Arc<Footprint>| Arc::as_ptr(f) as usize;
        let known =
            |f: &Arc<Footprint>| before.and_then(|b| Some(b.courtyards[*b.footprints.get(&address(f))?].clone()));
        let courtyards = board.footprints.iter().map(|f| known(f).unwrap_or_default());
        Self {
            limits: BoardLimits::new(&board.limits, &settings.limits),
            areas: areas::all(board),
            classes: classes::all(board, &settings),
            assignments: component_classes::assignments(&settings.class_rules),
            component_classes: board.footprints.iter().map(|_| OnceLock::new()).collect(),
            pairs: pairs::all(board),
            footprints: board
                .footprints
                .iter()
                .enumerate()
                .map(|(n, f)| (address(f), n))
                .collect(),
            courtyards: courtyards.collect(),
            ties: board.footprints.iter().map(|_| OnceLock::new()).collect(),
            paths: Paths::default(),
            layer_names: RwLock::default(),
            nets_in_lower_case: OnceLock::new(),
            board: board.clone(),
            settings,
            draw_text,
        }
    }

    /// The text of the project's own rules.
    pub fn rule_text(&self) -> &str {
        let changed = self.board.custom_rules.as_ref();
        changed.or(self.settings.custom_rules.as_ref()).map_or("", |text| text)
    }

    /// How bad each kind of finding is, and which are accepted.
    pub fn check_settings(&self) -> &CheckSettings {
        self.board.check_settings.as_deref().unwrap_or(&self.settings.checks)
    }

    pub fn outline(&self, item: Item, layer: LayerId) -> Outline {
        shape::outline(item, layer, &self.board, self.draw_text)
    }

    pub fn strokes(&self, text: &Text, footprint: Option<&Footprint>) -> Strokes {
        shape::strokes(text, footprint, &self.board, self.draw_text)
    }

    pub fn net_name(&self, net: NetId) -> &str {
        self.board.nets.get(net.0 as usize).map_or("", |n| &n.name)
    }

    /// The nets by their names, as rules do not tell small letters from capital ones.
    pub fn nets_in_lower_case(&self) -> &HashMap<String, Vec<u32>> {
        self.nets_in_lower_case.get_or_init(|| {
            let mut nets: HashMap<String, Vec<u32>> = HashMap::new();
            for (n, net) in self
                .board
                .nets
                .iter()
                .enumerate()
                .filter(|(_, net)| !net.name.is_empty())
            {
                nets.entry(net.name.to_lowercase()).or_default().push(n as u32);
            }
            nets
        })
    }

    /// The class of a net, as a place in the list of classes.
    pub fn class_of(&self, net: NetId) -> u32 {
        let class = self.board.nets.get(net.0 as usize).map_or(0, |n| n.class);
        if (class as usize) < self.classes.len() {
            class
        } else {
            0
        }
    }

    /// Whether a net class, or a part of one, has a name that fits.
    pub fn has_class(&self, fits: impl Fn(&str) -> bool) -> bool {
        let parts = |class| self.class_parts(class).iter();
        (0..self.classes.len() as u32).any(|class| fits(self.class_name(class)) || parts(class).any(|name| fits(name)))
    }

    pub fn class(&self, class: u32) -> &ClassFacts {
        &self.classes[class as usize]
    }

    /// The names of the classes it is made of, the most important first.
    pub fn class_parts(&self, class: u32) -> &[Arc<str>] {
        &self.class(class).parts
    }

    /// Whether a net was put in a class, by itself or with others.
    pub fn is_in_class(&self, net: NetId, class: u32) -> bool {
        let classes = &self.board.classes;
        let (Some(own), Some(wanted)) = (classes.get(self.class_of(net) as usize), classes.get(class as usize)) else {
            return class == 0;
        };
        own.name == wanted.name || own.name.split(", ").any(|part| *part == *wanted.name)
    }

    /// Whether a class is one that somebody made, and not several of them put together for a net that is in all.
    pub fn is_class_whole(&self, class: u32) -> bool {
        let classes = &self.board.classes;
        let Some(class) = classes.get(class as usize) else {
            return true;
        };
        let is_known = |part: &str| classes.iter().any(|known| *known.name == *part);
        !class.name.contains(", ") || !class.name.split(", ").all(is_known)
    }

    pub fn class_name(&self, class: u32) -> &str {
        &self.class(class).name
    }

    pub fn classes(&self) -> &[ClassFacts] {
        &self.classes
    }

    /// The pair that a net is one half of.
    pub fn pair(&self, net: NetId) -> Option<&Pair> {
        self.pairs.get(net.0 as usize)?.as_ref()
    }

    pub fn footprint_details(&self, f: &Footprint) -> FootprintDetails {
        self.of_footprint(f).cloned().unwrap_or_default()
    }

    fn of_footprint(&self, f: &Footprint) -> Option<&FootprintDetails> {
        self.settings.footprints.get(&f.src?)
    }

    /// The names of the groups around an item, or else those of its footprint.
    pub fn groups(&self, item: Item) -> &[Arc<str>] {
        let of = |source: ecad_model::Source| self.settings.groups.get(&source?);
        let footprint = || of(item.footprint()?.src);
        of(item.source()).or_else(footprint).map_or(&[], |names| names)
    }

    pub fn footprint_index(&self, f: &Footprint) -> Option<usize> {
        self.footprints.get(&(std::ptr::from_ref(f) as usize)).copied()
    }

    pub fn courtyards(&self, f: &Footprint) -> Cow<'_, Courtyards> {
        match self.footprint_index(f) {
            Some(n) => Cow::Borrowed(self.courtyards[n].get_or_init(|| Courtyards::new(f, &self.board))),
            // One that is still being placed.
            None => Cow::Owned(Courtyards::new(f, &self.board)),
        }
    }

    /// Whether copper of a net tie may touch `net`.
    pub fn is_tied(&self, item: Item, net: NetId) -> bool {
        let Some(footprint) = item.footprint().filter(|f| !f.net_ties.is_empty()) else {
            return false;
        };
        match self.footprint_index(footprint) {
            Some(n) => self.ties[n]
                .get_or_init(|| Ties::new(footprint, &self.board))
                .allows(item, net),
            None => Ties::new(footprint, &self.board).allows(item, net),
        }
    }

    /// Whether a rule means this footprint with `written`: a reference, a library name, or a
    /// component class as `${CLASS:name}`.
    pub fn is_meant(&self, f: &Footprint, written: &str) -> bool {
        let class = written.get(..8).filter(|start| start.eq_ignore_ascii_case("${class:"));
        if class.is_some() && written.ends_with('}') {
            let name = &written[8..written.len() - 1];
            return self.component_classes(f).iter().any(|c| **c == *name);
        }
        matches_wildcard(written, f.reference()) || (written.contains(':') && matches_wildcard(written, &f.library))
    }

    pub fn footprints_meant(&self, written: &str) -> Vec<usize> {
        let all = self.board.footprints.iter().enumerate();
        all.filter(|(_, f)| self.is_meant(f, written)).map(|(n, _)| n).collect()
    }

    /// The areas with a name or, in rules that KiCad wrote, a uuid.
    pub fn areas_named(&self, written: &str) -> Vec<usize> {
        let fits = |area: &AreaFacts| {
            area.zone
                .name
                .as_deref()
                .is_some_and(|name| matches_wildcard(written, name))
        };
        (0..self.areas.len()).filter(|&n| fits(&self.areas[n])).collect()
    }

    /// The layers a name or wildcard means, as `*.Cu`. Both the fixed names and the user's own count.
    pub fn layers_named(&self, pattern: &str) -> LayerSet {
        if let Some(known) = self
            .layer_names
            .read()
            .ok()
            .and_then(|names| names.get(pattern).copied())
        {
            return known;
        }
        let found = self.find_layers(pattern);
        if let Ok(mut names) = self.layer_names.write() {
            names.insert(pattern.into(), found);
        }
        found
    }

    fn find_layers(&self, pattern: &str) -> LayerSet {
        // KiCad shows some layers under longer names, and rules may use those.
        let longer = |name: &str| {
            let (side, kind) = name.split_once('.')?;
            let kind = match kind {
                "SilkS" => "Silkscreen",
                "Adhes" => "Adhesive",
                "CrtYd" => "Courtyard",
                _ => return None,
            };
            Some(format!("{side}.{kind}"))
        };
        let fits = |name: &str| matches_wildcard(pattern, name);
        let layers = self.board.layers.iter().enumerate();
        layers
            .filter(|(_, l)| {
                fits(&l.name) || l.title.as_deref().is_some_and(fits) || longer(&l.name).is_some_and(|n| fits(&n))
            })
            .map(|(n, _)| LayerId(n as u8))
            .collect()
    }

    /// Whether an item is on the way between two pads of its net, named as `U1-3` or `U1`.
    pub fn is_between(&self, item: Item, from: &str, to: &str) -> bool {
        self.paths.have(item, from, to, &self.board)
    }

    pub fn side_of(&self, layer: LayerId) -> Side {
        self.board.layers.get(layer.0 as usize).map_or(Side::Inner, |l| l.side)
    }

    /// Whether `layers` has the silkscreen of the side that `layer` is on.
    pub fn has_silk_of(&self, layers: LayerSet, layer: LayerId) -> bool {
        let side = self.side_of(layer);
        layers.iter().any(|l| {
            let layer = self.board.layers.get(l.0 as usize);
            layer.is_some_and(|l| l.kind == LayerKind::Silk && l.side == side)
        })
    }
}
