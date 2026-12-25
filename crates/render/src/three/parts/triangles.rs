//! The 3D models of a footprint as plain triangles, for checks that need no picture.

use ecad_model::Footprint;
use glam::Vec3;

use super::{Library, place};

/// All models of a footprint that are shown, in millimetres from its origin, with x and y as in the footprint and z
/// up from the board it stands on. They stray by a few micrometres from what the files say.
pub fn triangles(footprint: &Footprint, library: &Library) -> Result<Vec<[[f32; 3]; 3]>, String> {
    let mut all = Vec::new();
    for model in footprint.models.iter().filter(|model| model.visible) {
        let shape = library.read(&model.path)?;
        let to = place(footprint, model, footprint.place.at, [0.0; 2]).as_affine3a();
        let corner = |index: &u32| {
            let corner = shape.corners.get(*index as usize)?;
            Some(to.transform_point3(Vec3::from(shape.place(corner))).to_array())
        };
        // The finest level: what is solid and what lets light through.
        let ranges = shape.levels[0].iter();
        let indices = ranges.filter_map(|range| shape.indices.get(range.start as usize..range.end as usize));
        for triangle in indices.flat_map(|indices| indices.as_chunks::<3>().0) {
            if let [Some(a), Some(b), Some(c)] = triangle.each_ref().map(corner) {
                all.push([a, b, c]);
            }
        }
    }
    Ok(all)
}
