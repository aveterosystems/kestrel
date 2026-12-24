use super::{
    Shape,
    stuff::{Stuff, stuff},
};

#[test]
fn a_block_has_six_sides_that_look_outwards() {
    let s = Shape::block([-1.0, -2.0, 0.0], [1.0, 2.0, 3.0], [0.5, 0.5, 0.5, 1.0]);
    let mut volume = 0.0;
    for t in s.indices[s.levels[0][0].start as usize..s.levels[0][0].end as usize]
        .as_chunks::<3>()
        .0
    {
        let p = t.map(|i| glam::Vec3::from(s.place(&s.corners[i as usize])));
        let n = (p[1] - p[0]).cross(p[2] - p[0]);
        volume += p[0].dot(n) / 6.0;
        let up = s.corners[t[0] as usize].normal;
        assert!(n.dot(glam::vec3(up[0] as f32, up[1] as f32, up[2] as f32)) > 0.0);
    }
    assert!((volume - 24.0).abs() < 1e-2, "{volume}");
}

#[test]
fn a_shape_comes_back_from_the_disk_or_not_at_all() {
    let s = Shape::block([-1.0, -2.0, 0.0], [1.0, 2.0, 3.0], [0.2, 0.4, 0.6, 0.5]);
    let bytes = s.to_bytes();
    assert_eq!(Shape::from_bytes(&bytes), Some(s));
    assert_eq!(Shape::from_bytes(&bytes[..bytes.len() - 1]), None);
    for at in 0..bytes.len() {
        let mut wrong = bytes.clone();
        wrong[at] ^= 4;
        assert_eq!(Shape::from_bytes(&wrong), None, "{at}");
    }
}

#[test]
fn pins_are_metal_and_bodies_are_not() {
    assert_eq!(stuff([0.824, 0.820, 0.781, 1.0]), Stuff::Metal);
    assert_eq!(stuff([0.859, 0.737, 0.494, 1.0]), Stuff::Metal);
    assert_eq!(stuff([0.8, 0.8, 0.8, 1.0]), Stuff::Metal);
    assert_eq!(stuff([0.148, 0.145, 0.145, 1.0]), Stuff::Plastic);
    assert_eq!(stuff([0.137, 0.402, 0.727, 1.0]), Stuff::Plastic);
    assert_eq!(stuff([0.895, 0.891, 0.813, 1.0]), Stuff::Matt);
}
