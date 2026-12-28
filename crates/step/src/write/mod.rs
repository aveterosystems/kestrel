//! Writing one STEP file (AP214) as an assembly: parts built here from raised shapes and triangles, and the products
//! of other STEP files copied in whole, each placed as often as asked. It is laid out the way KiCad's exporter lays
//! out its files, so that programs that read those read these.
//!
//! - `records`: numbering records, and numbers, texts and frames as the format spells them
//! - `prism`: a shape with holes raised into a solid of flat faces
//! - `solid`: triangles that close as a solid of flat faces
//! - `turned`: a round solid of cylinders and cones
//! - `shell`: other triangles as a shell of flat faces
//! - `copy`: the records of another file under new numbers, and the products at its top

mod copy;
mod prism;
mod records;
mod shell;
mod solid;
#[cfg(test)]
mod tests;
mod turned;

use glam::{DAffine3, DVec3};

use crate::mesh::{Colour, Mesh};
use crate::model::Error;
use records::{Records, list, text};

/// A STEP file being written.
pub struct Writer {
    records: Records,
    /// The application context that products are made in.
    application: u32,
    /// Millimetres, radians and how exact.
    context: u32,
    /// The assembly that every part is placed in.
    top: Product,
    /// Its own frame, from which every part is placed.
    origin: u32,
    /// Frames of the parts in it.
    places: Vec<u32>,
    /// Parts built here, whose shapes are written once they are whole.
    built: Vec<Built>,
}

/// A part that can be placed: one built here, or one at the top of a copied file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    definition: u32,
    shape: u32,
}

/// A product and the shape that stands for it.
struct Product {
    definition: u32,
    shape: u32,
}

/// What a part built here is made of so far.
struct Built {
    shape: u32,
    items: Vec<u32>,
    styles: Vec<u32>,
}

impl Writer {
    /// An empty assembly called `name`.
    pub fn new(name: &str) -> Self {
        let mut records = Records::new();
        let application = records.add("APPLICATION_CONTEXT('core data for automotive mechanical design processes')");
        records.add(&format!(
            "APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{application})"
        ));
        let context = context(&mut records);
        let top = product(&mut records, application, name);
        let origin = records.axis(DVec3::ZERO, DVec3::Z, DVec3::X);
        Self {
            records,
            application,
            context,
            top,
            origin,
            places: vec![],
            built: vec![],
        }
    }

    /// A part to be built with [`Writer::prism`] and [`Writer::mesh`].
    pub fn part(&mut self, name: &str) -> Part {
        let product = product(&mut self.records, self.application, name);
        let origin = self.records.axis(DVec3::ZERO, DVec3::Z, DVec3::X);
        self.built.push(Built {
            shape: product.shape,
            items: vec![origin],
            styles: vec![],
        });
        Part {
            definition: product.definition,
            shape: product.shape,
        }
    }

    /// Adds a solid to a part: the outside and holes in `rings`, in millimetres, raised from `z[0]` to `z[1]`.
    /// Whether it had an area to raise.
    pub fn prism(&mut self, part: Part, colour: Colour, rings: &[Vec<[f64; 2]>], z: [f64; 2]) -> bool {
        let solid = prism::prism(&mut self.records, rings, z);
        self.add_item(part, solid, colour)
    }

    /// Adds triangles to a part, as they are, in millimetres. Whether any had an area.
    pub fn mesh(&mut self, part: Part, mesh: &Mesh) -> bool {
        let mut any = false;
        for piece in &mesh.pieces {
            let surface = shell::shell(&mut self.records, piece);
            any |= self.add_item(part, surface, piece.colour);
        }
        any
    }

    /// Adds triangles that close as a solid, in millimetres. Where they leave a gap they become a surface. Whether any
    /// had an area.
    pub fn solid(&mut self, part: Part, mesh: &Mesh) -> bool {
        let mut any = false;
        for piece in &mesh.pieces {
            let corner = |i: &u32| {
                piece
                    .vertices
                    .get(*i as usize)
                    .map(|v| DVec3::from(v.at.map(f64::from)))
            };
            let triangles: Vec<[DVec3; 3]> = piece
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .filter_map(|t| Some([corner(&t[0])?, corner(&t[1])?, corner(&t[2])?]))
                .collect();
            let item = solid::solid(&mut self.records, &triangles);
            let item = item.or_else(|| shell::shell(&mut self.records, piece));
            any |= self.add_item(part, item, piece.colour);
        }
        any
    }

    /// Adds a round solid about the z axis of `to`: heights that go up, with the radius at each. Whether it had a size.
    pub fn turned(&mut self, part: Part, colour: Colour, rings: &[[f64; 2]], to: DAffine3) -> bool {
        let solid = turned::turned(&mut self.records, rings, to);
        self.add_item(part, solid, colour)
    }

    /// Copies every record of another STEP file, and gives the parts at the top of it.
    pub fn copy(&mut self, data: &[u8]) -> Result<Vec<Part>, Error> {
        let roots = copy::copy(&mut self.records, data)?;
        let part = |r: copy::Root| Part {
            definition: r.definition,
            shape: r.shape,
        };
        Ok(roots.into_iter().map(part).collect())
    }

    /// Places a part in the assembly, under a name such as the reference of the part on the board. `to` takes the
    /// part's millimetres to the assembly's; what scales or mirrors in it is left out.
    pub fn place(&mut self, part: Part, name: &str, to: DAffine3) {
        let turn = to.matrix3;
        let up = turn.z_axis.normalize_or(DVec3::Z);
        let across = turn.x_axis.reject_from(up).normalize_or(up.any_orthonormal_vector());
        let place = self.records.axis(to.translation, up, across);
        self.places.push(place);
        let count = self.places.len();
        let r = &mut self.records;
        let moved = r.add(&format!("ITEM_DEFINED_TRANSFORMATION('','',#{},#{place})", self.origin));
        let link = r.take(1);
        r.put(
            link,
            &format!(
                "( REPRESENTATION_RELATIONSHIP('','',#{},#{}) REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{moved}) SHAPE_REPRESENTATION_RELATIONSHIP() )",
                part.shape, self.top.shape
            ),
        );
        let usage = r.add(&format!(
            "NEXT_ASSEMBLY_USAGE_OCCURRENCE('{}',{},'',#{},#{},$)",
            count,
            text(name),
            self.top.definition,
            part.definition
        ));
        let shape = r.add(&format!(
            "PRODUCT_DEFINITION_SHAPE('Placement','Placement of an item',#{usage})"
        ));
        r.add(&format!("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{link},#{shape})"));
    }

    /// The whole file. `file` is the name it is saved under and `program` what made it.
    pub fn finish(mut self, file: &str, program: &str) -> String {
        let context = self.context;
        let mut items = vec![self.origin];
        items.append(&mut self.places);
        let top = format!("SHAPE_REPRESENTATION('',{},#{context})", list(&items));
        self.records.put(self.top.shape, &top);
        let mut styles = vec![];
        for built in std::mem::take(&mut self.built) {
            let shape = format!("SHAPE_REPRESENTATION('',{},#{context})", list(&built.items));
            self.records.put(built.shape, &shape);
            styles.extend(built.styles);
        }
        if !styles.is_empty() {
            self.records.add(&format!(
                "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',{},#{context})",
                list(&styles)
            ));
        }
        let program = text(program);
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('Board assembly'),'2;1');\n\
             FILE_NAME({},'',(''),(''),{program},{program},'');\n\
             FILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
            text(file),
            self.records.text
        )
    }

    /// Adds a solid or a surface to a part built here, with its colour.
    fn add_item(&mut self, part: Part, item: Option<u32>, colour: Colour) -> bool {
        let Some(item) = item else { return false };
        let style = self.records.colour(item, colour);
        let Some(built) = self.built.iter_mut().find(|b| b.shape == part.shape) else {
            return false;
        };
        built.items.push(item);
        built.styles.push(style);
        true
    }
}

/// Millimetres, radians and steradians, to a micrometre's thousandth.
fn context(records: &mut Records) -> u32 {
    let length = records.add("( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) )");
    let angle = records.add("( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) )");
    let solid = records.add("( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() )");
    let exact = records.add(&format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-06),#{length},'distance_accuracy_value','confusion accuracy')"
    ));
    records.add(&format!(
        "( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{exact})) \
         GLOBAL_UNIT_ASSIGNED_CONTEXT((#{length},#{angle},#{solid})) REPRESENTATION_CONTEXT('Context #1','3D Context with UNIT and UNCERTAINTY') )"
    ))
}

/// A product with its definition, and a number kept for its shape, which is written once it is whole.
fn product(records: &mut Records, application: u32, name: &str) -> Product {
    let name = text(name);
    let context = records.add(&format!("PRODUCT_CONTEXT('',#{application},'mechanical')"));
    let product = records.add(&format!("PRODUCT({name},{name},'',(#{context}))"));
    records.add(&format!("PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{product}))"));
    let formation = records.add(&format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
    let kind = records.add(&format!(
        "PRODUCT_DEFINITION_CONTEXT('part definition',#{application},'design')"
    ));
    let definition = records.add(&format!("PRODUCT_DEFINITION('design','',#{formation},#{kind})"));
    let shape_of = records.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{definition})"));
    let shape = records.take(1);
    records.add(&format!("SHAPE_DEFINITION_REPRESENTATION(#{shape_of},#{shape})"));
    Product { definition, shape }
}
