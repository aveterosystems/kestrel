//! Changing what a body is made of by hand: adding, copying and removing its parts, and their choices.

use ecad_model::{Nm, mm};
use ecad_render::three::pads::Outline;

use super::{Axis, Body, Cut, Edge, Figure, Form, Material, Origin, PinKind, Pins, Row, Shape, Solid};

/// Something of a body that can be selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    Solid(usize),
    /// A solid, and which of its cuts.
    Cut(usize, usize),
    Pins(usize),
}

impl Body {
    /// Everything that can be selected, in the order that [`told`](Self::told) has after the total.
    pub fn parts(&self) -> Vec<Part> {
        let solids = self.solids.iter().enumerate().flat_map(|(n, solid)| {
            let cuts = (0..solid.cuts.len()).map(move |k| Part::Cut(n, k));
            std::iter::once(Part::Solid(n)).chain(cuts)
        });
        solids.chain((0..self.pins.len()).map(Part::Pins)).collect()
    }

    pub fn shape(&self, part: Part) -> Option<&Shape> {
        match part {
            Part::Solid(n) => Some(&self.solids.get(n)?.shape),
            Part::Cut(n, k) => Some(&self.solids.get(n)?.cuts.get(k)?.shape),
            Part::Pins(_) => None,
        }
    }

    pub(super) fn shape_mut(&mut self, part: Part) -> Option<&mut Shape> {
        match part {
            Part::Solid(n) => Some(&mut self.solids.get_mut(n)?.shape),
            Part::Cut(n, k) => Some(&mut self.solids.get_mut(n)?.cuts.get_mut(k)?.shape),
            Part::Pins(_) => None,
        }
    }

    pub fn rows(&self, part: Part) -> &[Row] {
        match part {
            Part::Solid(n) => self.solids.get(n).map_or(&[], |solid| &solid.rows),
            Part::Cut(n, k) => {
                let cut = self.solids.get(n).and_then(|solid| solid.cuts.get(k));
                cut.map_or(&[], |cut| &cut.rows)
            }
            Part::Pins(_) => &[],
        }
    }

    pub(super) fn rows_mut(&mut self, part: Part) -> Option<&mut Vec<Row>> {
        match part {
            Part::Solid(n) => Some(&mut self.solids.get_mut(n)?.rows),
            Part::Cut(n, k) => Some(&mut self.solids.get_mut(n)?.cuts.get_mut(k)?.rows),
            Part::Pins(_) => None,
        }
    }

    /// Adds a solid on the board: on all of the body that the footprint draws, or else at the origin. It is as big as the
    /// total, or that body, or a few millimetres.
    pub fn add_solid(&mut self, form: Form, drawn: Option<&Outline>) -> Part {
        let from = self.source(Origin::User);
        let mut size = [5_000_000, 3_000_000, 2_000_000];
        let mut at = [0; 3];
        if let Some(Outline { min, max, .. }) = drawn {
            (size[0], size[1]) = (mm(max[0] - min[0]), mm(max[1] - min[1]));
            (at[0], at[1]) = (mm((min[0] + max[0]) / 2.0), mm(-(min[1] + max[1]) / 2.0));
        }
        if let Some((sizes, _)) = &self.total {
            size = sizes.map(|size| size.usual);
        }
        let mut shape = shaped(form, size, from);
        shape.at = at.map(|at| Figure::new(at, from));
        self.solids.push(Solid {
            shape,
            ..Default::default()
        });
        Part::Solid(self.solids.len() - 1)
    }

    /// Adds a cut-out to a solid, into its top at the middle.
    pub fn add_cut(&mut self, solid: usize) -> Option<Part> {
        let shape = self.solids.get(solid)?.shape.clone();
        let from = shape.size[2].from;
        let size: [Nm; 3] = std::array::from_fn(|i| (shape.size[i].is / 2).max(500_000));
        let mut cut = shaped(Form::Box, size, from);
        cut.at = shape.at;
        cut.at[2].is += shape.size[2].is - size[2] / 2;
        let cuts = &mut self.solids[solid].cuts;
        cuts.push(Cut {
            shape: cut,
            rows: vec![],
        });
        Some(Part::Cut(solid, cuts.len() - 1))
    }

    /// Adds straight pins for all pads that no others name.
    pub fn add_pins(&mut self) -> Part {
        let from = self.source(Origin::User);
        self.pins.push(Pins {
            material: Material::Metal,
            from,
            ..Default::default()
        });
        let part = Part::Pins(self.pins.len() - 1);
        self.set_kind(part, PinKind::Straight);
        part
    }

    /// Puts a copy of a part after it.
    pub fn copy(&mut self, part: Part) -> Option<Part> {
        match part {
            Part::Solid(n) => {
                let copy = self.solids.get(n)?.clone();
                self.solids.insert(n + 1, copy);
                Some(Part::Solid(n + 1))
            }
            Part::Cut(n, k) => {
                let cuts = &mut self.solids.get_mut(n)?.cuts;
                let copy = cuts.get(k)?.clone();
                cuts.insert(k + 1, copy);
                Some(Part::Cut(n, k + 1))
            }
            Part::Pins(n) => {
                let copy = self.pins.get(n)?.clone();
                self.pins.insert(n + 1, copy);
                Some(Part::Pins(n + 1))
            }
        }
    }

    pub fn remove(&mut self, part: Part) {
        match part {
            Part::Solid(n) if n < self.solids.len() => drop(self.solids.remove(n)),
            Part::Cut(n, k) if self.shape(part).is_some() => drop(self.solids[n].cuts.remove(k)),
            Part::Pins(n) if n < self.pins.len() => drop(self.pins.remove(n)),
            _ => {}
        }
    }

    pub fn material(&self, part: Part) -> Option<Material> {
        match part {
            Part::Solid(n) => Some(self.solids.get(n)?.material),
            Part::Pins(n) => Some(self.pins.get(n)?.material),
            Part::Cut(..) => None,
        }
    }

    pub fn set_material(&mut self, part: Part, to: Material) {
        match part {
            Part::Solid(n) => self.solids.get_mut(n).into_iter().for_each(|solid| solid.material = to),
            Part::Pins(n) => self.pins.get_mut(n).into_iter().for_each(|pins| pins.material = to),
            Part::Cut(..) => {}
        }
    }

    /// Goes over to another form of the same size. An outline begins as the rectangle that a box has.
    pub fn set_form(&mut self, part: Part, to: Form) {
        let Some(shape) = self.shape_mut(part) else { return };
        let size = shape.size.map(|size| size.is.max(500_000));
        let mut other = shaped(to, size, shape.size[shape.along as usize].from);
        other.along = shape.along;
        if matches!(other.form, Form::Outline(_)) {
            let [across, up] = across(other.along).map(|axis| size[axis]);
            other.form = Form::Outline(rectangle(across, up, other.size[2].from));
        }
        other.at = shape.at;
        *shape = other;
    }

    pub fn set_along(&mut self, part: Part, to: Axis) {
        if let Some(shape) = self.shape_mut(part) {
            shape.along = to;
            // An outline has a size only along its axis, which another one had until now.
            if matches!(shape.form, Form::Outline(_)) {
                let long = shape.size.into_iter().find(|size| size.is != 0).unwrap_or_default();
                shape.size = [Figure::default(); 3];
                shape.size[to as usize] = long;
            }
        }
    }

    pub fn kind(&self, part: Part) -> Option<PinKind> {
        let Part::Pins(n) = part else { return None };
        Some(self.pins.get(n)?.kind)
    }

    /// Goes over to pins of another kind, with sizes to begin with. No document gives those, so they are assumed.
    pub fn set_kind(&mut self, part: Part, to: PinKind) {
        let Part::Pins(n) = part else { return };
        let Some(pins) = self.pins.get_mut(n) else { return };
        let is_bent = |kind| matches!(kind, PinKind::Gull | PinKind::J);
        if is_bent(pins.kind) && is_bent(to) {
            pins.kind = to;
            return;
        }
        let is_users = self.sources.get(pins.from) == Some(&Origin::User);
        let from = match is_users {
            true => pins.from,
            false => self.source(Origin::Assumed("a size to begin with".into())),
        };
        let pins = &mut self.pins[n];
        let figure = |is: Nm| Figure::new(is, from);
        let bare = Pins {
            kind: to,
            material: pins.material,
            pads: pins.pads.clone(),
            from,
            ..Default::default()
        };
        // shortcut: the same sizes for every footprint, take them from the pads once the checks aren't enough to go by.
        *pins = match to {
            PinKind::Straight => Pins {
                size: vec![figure(600_000)],
                below: figure(3_400_000),
                up: figure(1_000_000),
                ..bare
            },
            PinKind::Gull | PinKind::J => Pins {
                size: vec![figure(400_000), figure(150_000)],
                out: figure(700_000),
                foot: figure(600_000),
                ..bare
            },
            PinKind::Flat => Pins {
                size: vec![figure(400_000), figure(600_000), figure(100_000)],
                ..bare
            },
            PinKind::Without => bare,
        };
    }

    /// Whether it goes over the edge of the board on a side of the footprint.
    pub fn turn_over(&mut self, edge: Edge) {
        match self.over.iter().position(|one| *one == edge) {
            Some(at) => drop(self.over.remove(at)),
            None => self.over.push(edge),
        }
    }
}

fn shaped(form: Form, size: [Nm; 3], from: usize) -> Shape {
    let mut all = size.map(|size| Figure::new(size, from));
    let form = match form {
        Form::Outline(_) => {
            (all[0], all[1]) = Default::default();
            Form::Outline(rectangle(size[0], size[1], from))
        }
        form => form,
    };
    Shape {
        form,
        size: all,
        ..Default::default()
    }
}

/// The axes that an outline is drawn in.
fn across(along: Axis) -> [usize; 2] {
    match along {
        Axis::X => [1, 2],
        Axis::Y => [0, 2],
        Axis::Z => [0, 1],
    }
}

fn rectangle(wide: Nm, high: Nm, from: usize) -> Vec<[Figure; 2]> {
    let (x, y) = (wide / 2, high / 2);
    [[-x, -y], [x, -y], [x, y], [-x, y]]
        .map(|corner| corner.map(|is| Figure::new(is, from)))
        .into()
}
