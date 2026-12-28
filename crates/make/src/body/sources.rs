//! Where the sizes of a body are from while it is changed by hand: sources come with the first size that is from there,
//! and go with the last.

use super::{Body, Figure, Form, Origin, Part, Pins, Shape};

impl Body {
    /// The source that most of a part is from, which is that of its length.
    pub(super) fn from(&self, part: Part) -> usize {
        match part {
            Part::Pins(n) => self.pins.get(n).map_or(0, |pins| pins.from),
            _ => self
                .shape(part)
                .map_or(0, |shape| shape.size[shape.along as usize].from),
        }
    }

    /// The place of a source in the list, where it is put if it isn't there.
    pub(super) fn source(&mut self, origin: Origin) -> usize {
        if let Some(at) = self.sources.iter().position(|one| *one == origin) {
            return at;
        }
        self.sources.push(origin);
        self.sources.len() - 1
    }

    /// All sizes of a part are from there.
    pub(super) fn set_source(&mut self, part: Part, from: usize) {
        if let Part::Pins(n) = part
            && let Some(pins) = self.pins.get_mut(n)
        {
            pins.from = from;
            pins.figures().for_each(|figure| figure.from = from);
        }
        if let Some(shape) = self.shape_mut(part) {
            shape.figures().for_each(|figure| figure.from = from);
        }
        let rows = self.rows_mut(part).into_iter().flatten();
        rows.flat_map(|row| &mut row.step).for_each(|figure| figure.from = from);
    }

    /// Leaves out sources that nothing is from any more.
    pub(super) fn tidy(&mut self) {
        let mut is_used = vec![false; self.sources.len()];
        self.each_source(|from| is_used[*from] = true);
        let mut to = 0;
        let places: Vec<usize> = is_used
            .iter()
            .map(|used| {
                to += usize::from(*used);
                to.saturating_sub(1)
            })
            .collect();
        self.each_source(|from| *from = places[*from]);
        let mut used = is_used.iter();
        self.sources.retain(|_| used.next() == Some(&true));
    }

    /// Everything that names a source. A size of nothing is from nowhere.
    fn each_source(&mut self, mut act: impl FnMut(&mut usize)) {
        let mut of = |figure: &mut Figure| match figure.is {
            0 => figure.from = 0,
            _ => act(&mut figure.from),
        };
        for solid in &mut self.solids {
            let rows = solid
                .rows
                .iter_mut()
                .chain(solid.cuts.iter_mut().flat_map(|cut| &mut cut.rows));
            rows.flat_map(|row| &mut row.step).for_each(&mut of);
            solid.shape.figures().for_each(&mut of);
            for cut in &mut solid.cuts {
                cut.shape.figures().for_each(&mut of);
            }
        }
        self.pins.iter_mut().flat_map(Pins::figures).for_each(&mut of);
        self.pins.iter_mut().for_each(|pins| act(&mut pins.from));
        self.total.iter_mut().for_each(|(_, from)| act(from));
    }
}

impl Shape {
    fn figures(&mut self) -> impl Iterator<Item = &mut Figure> {
        let points = match &mut self.form {
            Form::Outline(points) => &mut points[..],
            Form::Box | Form::Cylinder => &mut [],
        };
        let edges = [&mut self.chamfer, &mut self.round, &mut self.corners];
        let plain = self.at.iter_mut().chain(&mut self.size).chain(edges);
        plain.chain(points.iter_mut().flatten())
    }
}

impl Pins {
    fn figures(&mut self) -> impl Iterator<Item = &mut Figure> {
        let single = [&mut self.below, &mut self.up, &mut self.out, &mut self.foot];
        self.size.iter_mut().chain(&mut self.span).chain(single)
    }
}
