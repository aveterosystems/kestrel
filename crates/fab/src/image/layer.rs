//! Everything that goes on one layer.
//!
//! What is drawn where follows PlotStandardLayer in KiCad's pcbnew/plot_board_layers.cpp, and the
//! aperture functions follow BRDITEMS_PLOTTER in pcbnew/plot_brditems_plotter.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::{
    Board, Footprint, Layer, LayerId, LayerKind, NetId, Pad, PadKind, PadUse, Placement, Shape, Side, Text, TrackShape,
    Via, Zone,
};

use super::{Aperture, Ink, Mark, Owner, Pin, openings, pads, shapes, texts};
use crate::finding::{Finding, FindingKind};
use crate::options::Options;

/// The marks of a layer in the order they are drawn, and what is not as it was meant.
pub(crate) fn marks<'a>(board: &'a Board, id: LayerId, options: &Options) -> (Vec<Mark<'a>>, Vec<Finding>) {
    let Some(layer) = board.layers.get(id.0 as usize) else {
        return Default::default();
    };
    let mut artist = Artist {
        board,
        id,
        layer,
        options,
        marks: vec![],
        findings: vec![],
    };
    artist.draw();
    if layer.kind == LayerKind::Silk && options.cut_silk {
        artist.cut_silk();
    }
    (artist.marks, artist.findings)
}

struct Artist<'a, 'o> {
    board: &'a Board,
    id: LayerId,
    layer: &'a Layer,
    options: &'o Options,
    marks: Vec<Mark<'a>>,
    findings: Vec<Finding>,
}

impl<'a> Artist<'a, '_> {
    fn draw(&mut self) {
        let (board, id) = (self.board, self.id);
        board.footprints.iter().for_each(|p| self.part(p));
        for track in board.tracks.iter().filter(|t| t.layer == id) {
            let width = track.width;
            let ink = match track.shape {
                TrackShape::Line { start, end } => Ink::Line { start, end, width },
                TrackShape::Arc(arc) => Ink::Arc { arc, width },
            };
            self.add(ink, self.function("Conductor"), self.net_owner(track.net));
        }
        board.vias.iter().for_each(|v| self.via(v));
        for shape in board.shapes.iter().filter(|s| s.layer == id) {
            let function = use_of(shape.net);
            self.shape(shape, &Placement::default(), function, self.net_owner(shape.net));
        }
        board.texts.iter().for_each(|t| self.text(t, None));
        board.zones.iter().for_each(|z| self.zone(z, None));
        if self.layer.kind == LayerKind::Mask {
            self.join_openings();
        }
    }

    fn join_openings(&mut self) {
        let web = self.board.limits.mask_min_width;
        if web > 0 {
            let open: Vec<Ink> = self.marks.iter().map(|m| m.ink.clone()).collect();
            for ink in openings::joins(&open, web) {
                self.add(ink, Some("Material"), Owner::default());
            }
        }
    }

    fn part(&mut self, part: &'a Footprint) {
        let id = self.id;
        for pad in part.pads.iter().filter(|p| p.layers.contains(id)) {
            self.pad(pad, part);
        }
        let owner = self.part_owner(part);
        for shape in part.shapes.iter().filter(|s| s.layer == id) {
            self.shape(shape, &part.place, "EtchedComponent", owner);
        }
        // Words on the board's edge would be milled.
        if self.layer.kind != LayerKind::Edge {
            let drawn = part.properties.iter().filter_map(|p| p.text.as_ref());
            drawn.chain(&part.texts).for_each(|t| self.text(t, Some(part)));
        }
        part.zones.iter().for_each(|z| self.zone(z, Some(part)));
    }

    fn pad(&mut self, pad: &'a Pad, part: &'a Footprint) {
        let copper = self.is_copper();
        let look = pad.on(self.id);
        if copper && pads::is_bare_hole(&look) {
            return;
        }
        let margin = pads::margin(&look, self.layer.kind, self.board);
        let Some(aperture) = pads::aperture(&look, margin) else {
            return;
        };
        let owner = Owner {
            net: copper.then(|| self.pad_net(pad)),
            pin: (copper && self.is_outer()).then(|| Pin {
                number: &pad.number,
                name: pad
                    .function
                    .as_deref()
                    .filter(|n| !n.is_empty() && !pad.number.is_empty()),
            }),
            ..self.part_owner(part)
        };
        let at = pads::centre(&look, &part.place);
        self.add(
            Ink::Flash { aperture, at },
            self.function(self.pad_function(pad)),
            owner,
        );
    }

    fn pad_function(&self, pad: &Pad) -> &'static str {
        let outer = self.is_outer();
        match pad.used_as {
            _ if pad.kind == PadKind::Unplated => return "WasherPad",
            PadUse::GlobalFiducial => return "FiducialPad,Global",
            PadUse::LocalFiducial => return "FiducialPad,Local",
            PadUse::Heatsink => return "HeatsinkPad",
            PadUse::Castellated => return "CastellatedPad",
            PadUse::Bga if outer => return "BGAPad,CuDef",
            PadUse::TestPoint if outer => return "TestPad",
            _ => {}
        }
        match pad.kind {
            PadKind::Unplated => "WasherPad",
            PadKind::Through => "ComponentPad",
            _ if !outer => "Conductor",
            PadKind::Edge => "ConnectorPad",
            PadKind::Smd if pads::mask_margin(pad, &self.board.limits) < 0 => "SMDPad,SMDef",
            PadKind::Smd => "SMDPad,CuDef",
        }
    }

    /// The pad's net, `N/C` for a pin that is joined to nothing, or nothing for a pad that is no pin.
    fn pad_net(&self, pad: &Pad) -> &'a str {
        match self.net_name(pad.net) {
            _ if pad.kind == PadKind::Unplated || pad.number.is_empty() => "",
            "" => "N/C",
            name => name,
        }
    }

    fn via(&mut self, via: &Via) {
        let limits = &self.board.limits;
        let size = via.size_on(self.id);
        let width = match self.layer.kind {
            LayerKind::Copper(_) if via.pads.contains(self.id) => size,
            LayerKind::Mask if self.is_open(via) => size + 2 * limits.mask_margin.max(-size / 2),
            _ => return,
        };
        if width > 0 {
            let aperture = Aperture::circle(width);
            let owner = self.net_owner(via.net);
            self.add(Ink::Flash { aperture, at: via.at }, self.function("ViaPad"), owner);
        }
    }

    /// Whether the mask on this side leaves a via bare.
    fn is_open(&self, via: &Via) -> bool {
        let (board, side) = (self.board, self.layer.side);
        match self.options.tented {
            Some(tented) => !tented && board.reaches(via, side),
            None => board.is_bare(via, side),
        }
    }

    fn shape(&mut self, shape: &Shape, place: &Placement, function: &'static str, owner: Owner<'a>) {
        for ink in shapes::inks(shape, place) {
            self.add(ink, self.function(function), owner);
        }
    }

    fn text(&mut self, text: &Text, part: Option<&'a Footprint>) {
        if text.layer != self.id || !text.visible {
            return;
        }
        let owner = part.map_or(self.net_owner(NetId::NONE), |p| self.part_owner(p));
        for ink in texts::inks(text, part, self.board, &mut self.findings) {
            self.add(ink, self.function("NonConductor"), owner);
        }
    }

    fn zone(&mut self, zone: &Zone, part: Option<&'a Footprint>) {
        if zone.keepout.is_some() || !zone.layers.contains(self.id) {
            return;
        }
        let id = self.id;
        let owner = Owner {
            part: part.map(Footprint::reference),
            ..self.net_owner(zone.net)
        };
        for fill in zone.fills.iter().filter(|f| f.layer == id) {
            let ink = Ink::Region(vec![fill.outline.clone()]);
            self.add(ink, self.function(use_of(zone.net)), owner);
        }
        // Copper may be missing from one layer alone because nothing there is joined to the net.
        if zone.fills.is_empty() {
            let name = zone.name.as_deref().filter(|n| !n.is_empty());
            self.findings.push(Finding {
                kind: FindingKind::UnfilledZone,
                what: name.unwrap_or(self.net_name(zone.net)).to_owned(),
                layer: Some(self.layer.name.clone()),
                at: zone.outline.first().and_then(|r| r.first()).copied(),
            });
        }
    }

    /// Takes the mask's openings on the same side out of the silkscreen.
    fn cut_silk(&mut self) {
        let same = |l: &Layer| l.kind == LayerKind::Mask && l.side == self.layer.side;
        let Some(mask) = self.board.layers.iter().position(same) else {
            return;
        };
        let (openings, _) = marks(self.board, LayerId(mask as u8), self.options);
        self.marks.extend(openings.into_iter().map(|m| Mark {
            clear: true,
            owner: Owner::default(),
            ..m
        }));
    }

    fn add(&mut self, ink: Ink, function: Option<&'static str>, owner: Owner<'a>) {
        self.marks.push(Mark {
            ink,
            clear: false,
            function,
            owner,
        });
    }

    /// The aperture function of something that does this on copper.
    fn function(&self, on_copper: &'static str) -> Option<&'static str> {
        match self.layer.kind {
            LayerKind::Copper(_) => Some(on_copper),
            LayerKind::Edge => Some("Profile"),
            LayerKind::Mask | LayerKind::Paste | LayerKind::Silk | LayerKind::Adhesive => Some("Material"),
            _ => None,
        }
    }

    fn is_copper(&self) -> bool {
        matches!(self.layer.kind, LayerKind::Copper(_))
    }

    fn is_outer(&self) -> bool {
        self.layer.side != Side::Inner
    }

    fn net_name(&self, net: NetId) -> &'a str {
        self.board.nets.get(net.0 as usize).map_or("", |n| &n.name)
    }

    fn net_owner(&self, net: NetId) -> Owner<'a> {
        Owner {
            net: self.is_copper().then(|| self.net_name(net)),
            ..Default::default()
        }
    }

    fn part_owner(&self, part: &'a Footprint) -> Owner<'a> {
        Owner {
            part: Some(part.reference()).filter(|r| !r.is_empty()),
            ..self.net_owner(NetId::NONE)
        }
    }
}

/// What copper of a net is for.
fn use_of(net: NetId) -> &'static str {
    if net == NetId::NONE {
        "NonConductor"
    } else {
        "Conductor"
    }
}
