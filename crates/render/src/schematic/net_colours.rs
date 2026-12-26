//! Wires, buses, junctions and pins in the colours of their nets: a band behind them, and the wire itself unless the file
//! gives it a colour of its own.

use std::collections::HashMap;

use ecad_model::NetClasses;
use ecad_nets::{Item, Net, Page, pins};

use super::{SheetStyle, painter::own};

impl SheetStyle {
    /// What on one use of a sheet has the colour of its net, with that colour as the shader takes it.
    pub(super) fn wire_colours(&self, page: &Page) -> HashMap<Item, u32> {
        let (Some(settings), Some(nets)) = (&self.net_colours, page.nets) else {
            return HashMap::new();
        };
        if !settings.has_colours() {
            return HashMap::new();
        }
        let mut classes = NetClasses::new(settings.clone());
        let mut known: HashMap<Net, Option<u32>> = HashMap::new();
        let mut colour_of = |item: Item| {
            let net = nets.net(page.instance, item)?;
            let colour = known.entry(net).or_insert_with(|| {
                let name = nets.name(net);
                settings.sheet_colour(name, &classes.of(name).name)
            });
            colour.map(|colour| {
                let [_, r, g, b] = colour.to_be_bytes();
                own([r, g, b, 255], false)
            })
        };
        let sheet = page.sheet();
        let wires = (0..sheet.wires.len() as u32).map(Item::Wire);
        let entries = (0..sheet.bus_entries.len() as u32).map(Item::BusEntry);
        let junctions = (0..sheet.junctions.len() as u32).map(Item::Junction);
        // Many labels stand on a pin without any wire.
        let pins = sheet.symbols.iter().enumerate().flat_map(|(i, symbol)| {
            let count = pins(sheet, symbol, page.unit(symbol)).count() as u32;
            (0..count).map(move |n| Item::Pin(i as u32, n))
        });
        let all = wires.chain(entries).chain(junctions).chain(pins);
        all.filter_map(|item| Some((item, colour_of(item)?))).collect()
    }
}
