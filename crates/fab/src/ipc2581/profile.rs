//! The board's outline with its cut-outs, from the lines drawn on its edge.

use ecad_model::Board;

use super::dictionary::polygon;
use super::xml::Xml;
use crate::options::Options;
use crate::outline::rings;

/// Writes the profile. Nothing when the edge does not close, as then it has no inside.
pub(super) fn profile(board: &Board, options: &Options, xml: &mut Xml) {
    let Some(rings) = rings(board, options) else {
        return;
    };
    let Some((outer, holes)) = rings.split_first() else {
        return;
    };
    xml.open("Profile", &[]);
    polygon(xml, "Polygon", outer, options.origin);
    for hole in holes {
        polygon(xml, "Cutout", hole, options.origin);
    }
    xml.close();
}
