use glam::{DAffine3, DMat3, DVec3};

use super::*;
use crate::{Model, Piece, Vertex};

const GREEN: Colour = [0.0, 0.5, 0.2, 1.0];

/// The box around every triangle of a file, read back as the 3D view reads models.
fn extent(file: &str) -> (DVec3, DVec3, usize) {
    let model = Model::new(file.as_bytes()).unwrap();
    let mesh = model.mesh(0.01);
    let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for vertex in mesh.pieces.iter().flat_map(|p| &p.vertices) {
        let at = DVec3::from(vertex.at.map(f64::from));
        (low, high) = (low.min(at), high.max(at));
    }
    (low, high, mesh.failed)
}

fn square(from: f64, to: f64) -> Vec<[f64; 2]> {
    vec![[from, from], [to, from], [to, to], [from, to]]
}

fn near(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-3
}

#[test]
fn a_raised_shape_with_a_hole_reads_back_at_its_size() {
    let mut writer = Writer::new("board");
    let board = writer.part("board");
    assert!(writer.prism(board, GREEN, &[square(0.0, 10.0), square(4.0, 6.0)], [0.0, 1.6]));
    assert!(!writer.prism(board, GREEN, &[vec![[0.0, 0.0], [1.0, 1.0]]], [0.0, 1.0]));
    writer.place(board, "board", DAffine3::IDENTITY);
    let file = writer.finish("board.step", "Test");
    let (low, high, failed) = extent(&file);
    assert_eq!(failed, 0);
    assert!(
        near(low, DVec3::ZERO) && near(high, DVec3::new(10.0, 10.0, 1.6)),
        "{low} {high}"
    );
    // Ten faces: four outside, four in the hole, the top and the bottom.
    assert_eq!(file.matches("ADVANCED_FACE").count(), 10);
}

#[test]
fn copied_parts_are_placed_turned_and_as_often_as_asked() {
    let mut inner = Writer::new("model");
    let block = inner.part("block");
    inner.prism(block, GREEN, &[square(0.0, 1.0)], [0.0, 2.0]);
    inner.place(block, "block", DAffine3::IDENTITY);
    let model = inner.finish("model.step", "Test");

    let mut writer = Writer::new("board");
    let parts = writer.copy(model.as_bytes()).unwrap();
    assert_eq!(parts.len(), 1);
    // Turned a quarter about z, then moved; and once more upside down, as on the bottom of a board.
    let turned =
        DAffine3::from_mat3_translation(DMat3::from_rotation_z(90f64.to_radians()), DVec3::new(10.0, 0.0, 0.0));
    let below =
        DAffine3::from_mat3_translation(DMat3::from_rotation_x(180f64.to_radians()), DVec3::new(0.0, 0.0, -1.0));
    writer.place(parts[0], "R1", turned);
    writer.place(parts[0], "R2", below);
    let file = writer.finish("board.step", "Test");
    assert_eq!(file.matches("NEXT_ASSEMBLY_USAGE_OCCURRENCE(").count(), 3);
    let (low, high, _) = extent(&file);
    // R1 spans x 9..10, y 0..1, z 0..2; R2 x 0..1, y -1..0, z -3..-1.
    assert!(
        near(low, DVec3::new(0.0, -1.0, -3.0)) && near(high, DVec3::new(10.0, 1.0, 2.0)),
        "{low} {high}"
    );
}

#[test]
fn triangles_become_a_shell_with_shared_edges() {
    let vertex = |at: [f32; 3]| Vertex { at, normal: [0.0; 3] };
    let piece = Piece {
        colour: GREEN,
        vertices: [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
            .map(vertex)
            .into(),
        // A tetrahedron, and one triangle with no area.
        indices: vec![0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3, 0, 0, 1],
    };
    let mesh = Mesh {
        pieces: vec![piece],
        faces: 5,
        failed: 0,
    };
    let mut writer = Writer::new("model");
    let part = writer.part("model");
    assert!(writer.mesh(part, &mesh));
    writer.place(part, "U1", DAffine3::from_translation(DVec3::new(5.0, 5.0, 0.0)));
    let file = writer.finish("model.step", "Test");
    assert_eq!(file.matches("ADVANCED_FACE").count(), 4);
    assert_eq!(file.matches("EDGE_CURVE").count(), 6);
    let (low, high, failed) = extent(&file);
    assert_eq!(failed, 0);
    assert!(
        near(low, DVec3::new(5.0, 5.0, 0.0)) && near(high, DVec3::new(6.0, 6.0, 1.0)),
        "{low} {high}"
    );
}

#[test]
fn solids_that_meet_have_edges_of_their_own() {
    let vertex = |at: [f32; 3]| Vertex { at, normal: [0.0; 3] };
    let corners = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    let piece = Piece {
        colour: GREEN,
        vertices: corners.map(vertex).into(),
        // Two tetrahedra, one under the other, with a face of each between them.
        indices: vec![
            0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3, //
            0, 1, 2, 1, 0, 4, 2, 1, 4, 0, 2, 4,
        ],
    };
    let mut writer = Writer::new("model");
    let part = writer.part("model");
    let pieces = vec![piece];
    assert!(writer.mesh(
        part,
        &Mesh {
            pieces,
            faces: 8,
            failed: 0
        }
    ));
    let file = writer.finish("model.step", "Test");
    assert_eq!(file.matches("ADVANCED_FACE").count(), 8);
    assert_eq!(file.matches("EDGE_CURVE").count(), 12);
}
