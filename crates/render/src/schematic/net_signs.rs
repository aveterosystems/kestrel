//! What shows of the nets of a sheet: the colours of their wires, where their labels go on, and which wires make a pair.
//!
//! A net that has a colour of its own shows it as a band behind its wires, and as the wires themselves unless the file
//! gives those a colour. Any other that brings power has the colour of all supplies or grounds, with its labels and
//! power symbols. A net or a pin that is plotted has the colour of its trace before any other. Other pins of parts stay
//! as their symbol has them.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Net, Nets, Page, Power, pins};

use super::{
    PairRule, Plotted, SheetStyle, draw,
    painter::{Shade, own},
};

/// What shows of the nets on one use of a sheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetSigns {
    /// What isn't drawn in the usual colour, with its colour as the shader takes it.
    pub colours: HashMap<Item, u32>,
    /// What stands beside a label: the sheet and the square of its frame where its net goes on.
    pub elsewhere: HashMap<Item, String>,
    /// The differential pairs with the wires of both nets here.
    pub pairs: Vec<(PairRule, [Vec<u32>; 2])>,
    /// Lengths beside pairs are in mils.
    pub in_mils: bool,
    /// What a simulation found, beside the wire or label of each net that it is written by.
    pub readings: Vec<(String, Vec<Item>)>,
}

impl NetSigns {
    /// None before the nets are known.
    pub fn of(style: &SheetStyle, page: &Page) -> Self {
        let Some(nets) = page.nets else {
            return Self::default();
        };
        let mut looks = Looks::new(style, page, nets);
        let sheet = page.sheet();
        let elsewhere = |looks: &mut Looks| {
            let all = numbered(&sheet.labels, Item::Label);
            all.filter_map(|item| Some((item, looks.elsewhere(item)?))).collect()
        };
        Self {
            colours: looks.colours(),
            elsewhere: match style.elsewhere {
                true => elsewhere(&mut looks),
                false => HashMap::new(),
            },
            pairs: style
                .pairs
                .iter()
                .flat_map(|rules| pairs(page, nets, &rules.of))
                .collect(),
            in_mils: style.pairs.as_ref().is_some_and(|rules| rules.in_mils),
            readings: style
                .readings
                .as_ref()
                .map(|r| readings(page, nets, r))
                .unwrap_or_default(),
        }
    }

    /// The colours of things that have other numbers since an edit. The rest is not known until the nets are.
    pub fn moved(&self, now: impl Fn(Item) -> Option<Item>) -> Self {
        let colours = self.colours.iter();
        Self {
            colours: colours
                .filter_map(|(&item, &colour)| Some((now(item)?, colour)))
                .collect(),
            ..Self::default()
        }
    }
}

/// The places a net's reading may stand on the sheet, best first: its wires, longest first as
/// they have the most room, then its labels.
fn readings(page: &Page, nets: &Nets, by_net: &BTreeMap<Arc<str>, String>) -> Vec<(String, Vec<Item>)> {
    let sheet = page.sheet();
    let mut wires: Vec<Item> = numbered(&sheet.wires, Item::Wire)
        .filter(|item| matches!(item, Item::Wire(i) if sheet.wires[*i as usize].kind == WireKind::Wire))
        .collect();
    let length = |item: &Item| match item {
        Item::Wire(i) => sheet.wires[*i as usize].start.distance(sheet.wires[*i as usize].end),
        _ => 0.,
    };
    wires.sort_by(|a, b| length(b).total_cmp(&length(a)));
    let mut places: HashMap<Net, Vec<Item>> = HashMap::new();
    for item in wires.into_iter().chain(numbered(&sheet.labels, Item::Label)) {
        if let Some(net) = nets.net(page.instance, item) {
            places.entry(net).or_default().push(item);
        }
    }
    let mut found: Vec<_> = places
        .into_iter()
        .filter_map(|(net, items)| Some((by_net.get(nets.name(net))?.clone(), items)))
        .collect();
    // The same order each time the sheet is drawn, as a reading takes the room of those after it.
    found.sort_by_key(|(_, items)| items[0]);
    found
}

fn numbered<T>(list: &[T], kind: fn(u32) -> Item) -> impl Iterator<Item = Item> + use<T> {
    (0..list.len() as u32).map(kind)
}

/// Works out how each net looks, once for all that is on it.
struct Looks<'a> {
    page: &'a Page<'a>,
    nets: &'a Nets,
    /// What gives nets colours of their own.
    own: Option<(&'a NetSettings, NetClasses)>,
    plotted: &'a Plotted,
    /// Whether those that bring power have a colour.
    shows_power: bool,
    colours: HashMap<Net, Option<u32>>,
    elsewhere: HashMap<Net, Option<String>>,
}

impl<'a> Looks<'a> {
    fn new(style: &'a SheetStyle, page: &'a Page<'a>, nets: &'a Nets) -> Self {
        let settings = style.net_colours.as_ref().filter(|settings| settings.has_colours());
        Self {
            page,
            nets,
            own: settings.map(|settings| (&**settings, NetClasses::new(settings.clone()))),
            plotted: &style.plotted,
            shows_power: style.power,
            colours: HashMap::new(),
            elsewhere: HashMap::new(),
        }
    }

    fn colours(&mut self) -> HashMap<Item, u32> {
        let pins = self.plotted.pins.iter();
        let pins = pins.filter(|((instance, _), _)| *instance as usize == self.page.instance);
        let pins: HashMap<Item, u32> = pins.map(|((_, pin), colour)| (*pin, of_rgb(*colour))).collect();
        if self.own.is_none() && !self.shows_power && self.plotted.nets.is_empty() {
            return pins;
        }
        let sheet = self.page.sheet();
        let wires = numbered(&sheet.wires, Item::Wire)
            .chain(numbered(&sheet.bus_entries, Item::BusEntry))
            .chain(numbered(&sheet.junctions, Item::Junction));
        let mut out: HashMap<Item, u32> = wires.filter_map(|item| Some((item, self.colour(item)?))).collect();
        for item in numbered(&sheet.labels, Item::Label) {
            out.extend(self.colour(item).filter(|c| !is_own(*c)).map(|colour| (item, colour)));
        }
        let names_a_net = |symbol: &Symbol| {
            let def = symbol.def.and_then(|def| sheet.library.get(def));
            def.is_some_and(|def| def.power)
        };
        let symbols = (0..).zip(sheet.symbols.iter());
        for (i, _) in symbols.filter(|(_, symbol)| names_a_net(symbol)) {
            let colour = self.colour(Item::Pin(i, 0)).filter(|c| !is_own(*c));
            out.extend(colour.map(|colour| (Item::Symbol(i), colour)));
        }
        out.extend(pins);
        out
    }

    /// The colour of the net something is on, if that isn't the usual one.
    fn colour(&mut self, item: Item) -> Option<u32> {
        let net = self.nets.net(self.page.instance, item)?;
        if let Some(&known) = self.colours.get(&net) {
            return known;
        }
        let name = self.nets.name(net);
        let given = self.own.as_mut().and_then(|(settings, classes)| {
            let class = classes.of(name).name;
            settings.sheet_colour(name, &class)
        });
        let given = given.map(|colour| {
            let [_, r, g, b] = colour.to_be_bytes();
            of_rgb([r, g, b])
        });
        let plotted = self.plotted.nets.get(name).map(|colour| of_rgb(*colour));
        let colour = plotted.or(given).or_else(|| self.power(net));
        self.colours.insert(net, colour);
        colour
    }

    fn power(&self, net: Net) -> Option<u32> {
        let power = self.nets.power(self.page.schematic, net).filter(|_| self.shows_power)?;
        Some(match power {
            Power::Supply => Shade::Supply as u32,
            Power::Ground => Shade::Earth as u32,
        })
    }

    fn elsewhere(&mut self, label: Item) -> Option<String> {
        let net = self.nets.net(self.page.instance, label)?;
        let (page, nets) = (self.page, self.nets);
        let known = self.elsewhere.entry(net);
        known.or_insert_with(|| goes_on(page, nets, net)).clone()
    }
}

fn of_rgb([r, g, b]: [u8; 3]) -> u32 {
    own([r, g, b, 255], false)
}

/// Whether a colour is that of one net alone.
pub(super) fn is_own(colour: u32) -> bool {
    colour & 1 << 31 != 0
}

/// Where a net has the first pin of a part on another sheet, and on how many more it has any. Buses have none, and
/// supplies and grounds go nearly everywhere, which tells nobody anything.
fn goes_on(page: &Page, nets: &Nets, net: Net) -> Option<String> {
    if !nets.members(net).is_empty() || nets.power(page.schematic, net).is_some() {
        return None;
    }
    let mut first: BTreeMap<u32, Point> = BTreeMap::new();
    for &(instance, item) in nets.items(net) {
        if instance as usize != page.instance && !first.contains_key(&instance) {
            first.extend(end_of_pin(page.schematic, instance, item).map(|at| (instance, at)));
        }
    }
    let more = first.len().saturating_sub(1);
    let (instance, at) = first.into_iter().next()?;
    let name = &page.schematic.instances.get(instance as usize)?.name;
    let more = if more > 0 { format!(" +{more}") } else { String::new() };
    Some(format!("{name} {}{more}", draw::square(at)))
}

/// Where a pin of a part is joined.
fn end_of_pin(schematic: &Schematic, instance: u32, item: Item) -> Option<Point> {
    let Item::Pin(symbol, pin) = item else { return None };
    let page = Page::new(schematic, instance as usize)?;
    let sheet = page.sheet();
    let symbol = sheet.symbols.get(symbol as usize)?;
    if sheet.library.get(symbol.def?)?.power {
        return None;
    }
    let pin = pins(sheet, symbol, page.unit(symbol)).nth(pin as usize)?;
    Some(draw::pin_ends(symbol, pin).0)
}

/// The pairs of which both nets have wires on a page.
fn pairs(page: &Page, nets: &Nets, rules: &[PairRule]) -> Vec<(PairRule, [Vec<u32>; 2])> {
    let wires = |name: &str| {
        let items = nets.named(name).map_or(&[][..], |net| nets.items(net));
        let here = items.iter().filter(|(instance, _)| *instance as usize == page.instance);
        let mut wires: Vec<u32> = here
            .filter_map(|(_, item)| match item {
                Item::Wire(i) => Some(*i),
                _ => None,
            })
            .collect();
        wires.sort_unstable();
        wires
    };
    let both = |rule: &PairRule| (rule.clone(), [wires(&rule.nets[0]), wires(&rule.nets[1])]);
    let all = rules.iter().map(both);
    all.filter(|(_, [a, b])| !a.is_empty() && !b.is_empty()).collect()
}
