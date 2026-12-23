//! A part's 3D model as small as the graphics card can take it, at several levels of detail.

use std::{collections::HashMap, ops::Range};

use bytemuck::{Pod, Zeroable};

/// How fine each level is, in millimetres.
const FINE: [f64; 3] = [0.004, 0.02, 0.08];
/// The last level is the third with corners this far apart joined, in millimetres.
const JOINED: f32 = 0.3;
pub const LEVELS: usize = 4;
/// How far each level strays from the real shape, in millimetres.
pub const STRAY: [f32; LEVELS] = [0.004, 0.02, 0.08, 0.3];

/// 16 bytes: a place in the box of the shape, straight up, what it is made of, and its colour.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Pod, Zeroable)]
pub struct Corner {
    pub at: [u16; 3],
    pub stuff: u16,
    pub normal: [i8; 4],
    pub colour: [u8; 4],
}

/// What a surface is made of, which decides how it takes the light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum Stuff {
    Plastic,
    Metal,
    /// Matt, like paint or the body of a resistor.
    Matt,
}

/// STEP files only name colours, so what is metal has to be told from those.
fn stuff([r, g, b, _]: ecad_step::Colour) -> Stuff {
    let near = |c: [f32; 3]| (r - c[0]).abs() < 0.02 && (g - c[1]).abs() < 0.02 && (b - c[2]).abs() < 0.02;
    // Tinned pins, gilded pins and copper in KiCad's own models.
    let known = [
        [0.824, 0.820, 0.781],
        [0.859, 0.738, 0.496],
        [0.704, 0.270, 0.083],
        [0.849, 0.835, 0.797],
    ];
    let grey = r.max(g).max(b) - r.min(g).min(b) < 0.03 && (0.6..0.87).contains(&g);
    let golden = r > 0.7 && (0.72..0.92).contains(&(g / r)) && (0.42..0.68).contains(&(b / r)) && r - b > 0.25;
    if known.into_iter().any(near) || grey || golden {
        Stuff::Metal
    } else if r.max(g).max(b) > 0.86 {
        Stuff::Matt
    } else {
        Stuff::Plastic
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    /// Its box, in millimetres.
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub corners: Vec<Corner>,
    pub indices: Vec<u32>,
    /// For each level the triangles that hide what is behind them, then those that let light through.
    pub levels: [[Range<u32>; 2]; LEVELS],
}

impl Shape {
    pub fn read(data: &[u8]) -> Result<Self, ecad_step::Error> {
        let model = ecad_step::Model::new(data)?;
        let meshes = FINE.map(|t| model.mesh(t));
        let mut out = Self {
            min: [f32::MAX; 3],
            max: [f32::MIN; 3],
            ..Default::default()
        };
        for v in meshes.iter().flat_map(|m| &m.pieces).flat_map(|p| &p.vertices) {
            out.min = [0, 1, 2].map(|i| out.min[i].min(v.at[i]));
            out.max = [0, 1, 2].map(|i| out.max[i].max(v.at[i]));
        }
        if out.min[0] > out.max[0] {
            return Err(ecad_step::Error::Empty);
        }
        for (level, mesh) in meshes.iter().enumerate() {
            out.add(level, mesh, 0.0);
        }
        out.add(LEVELS - 1, &meshes[FINE.len() - 1], JOINED);
        Ok(out)
    }

    /// A plain box, for a part that has no model.
    pub fn block(min: [f32; 3], max: [f32; 3], colour: ecad_step::Colour) -> Self {
        let mut piece = ecad_step::Piece {
            colour,
            ..Default::default()
        };
        for axis in 0..3 {
            for up in [false, true] {
                let first = piece.vertices.len() as u32;
                let mut normal = [0.0; 3];
                normal[axis] = if up { 1.0 } else { -1.0 };
                for k in 0..4 {
                    let mut at = if up { max } else { min };
                    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
                    at[a] = if (k == 1 || k == 2) == up { max[a] } else { min[a] };
                    at[b] = if k >= 2 { max[b] } else { min[b] };
                    piece.vertices.push(ecad_step::Vertex { at, normal });
                }
                piece.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
            }
        }
        let mesh = ecad_step::Mesh {
            pieces: vec![piece],
            faces: 6,
            failed: 0,
        };
        let mut out = Self {
            min,
            max,
            ..Default::default()
        };
        out.add(0, &mesh, 0.0);
        let all = out.levels[0].clone();
        out.levels = std::array::from_fn(|_| all.clone());
        out
    }

    pub fn place(&self, c: &Corner) -> [f32; 3] {
        [0, 1, 2].map(|i| self.min[i] + (self.max[i] - self.min[i]) * c.at[i] as f32 / 65535.0)
    }

    pub fn bytes(&self) -> usize {
        size_of_val(&*self.corners) + size_of_val(&*self.indices)
    }

    /// Adds a mesh as one level. With `join` above zero, corners in one cell of that size become one.
    fn add(&mut self, level: usize, mesh: &ecad_step::Mesh, join: f32) {
        let mut known: HashMap<Corner, u32> = HashMap::new();
        let mut cells: HashMap<([i32; 3], [i8; 4], [u8; 4]), u32> = HashMap::new();
        for clear in [false, true] {
            let from = self.indices.len() as u32;
            for p in mesh.pieces.iter().filter(|p| (p.colour[3] < 0.99) == clear) {
                let made = stuff(p.colour) as u16;
                let colour = p.colour.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                let names: Vec<u32> = p
                    .vertices
                    .iter()
                    .map(|v| {
                        let at = [0, 1, 2].map(|i| {
                            let wide = self.max[i] - self.min[i];
                            let t = if wide > 0.0 {
                                (v.at[i] - self.min[i]) / wide
                            } else {
                                0.0
                            };
                            (t.clamp(0.0, 1.0) * 65535.0).round() as u16
                        });
                        let n = |i: usize| (v.normal[i].clamp(-1.0, 1.0) * 127.0).round() as i8;
                        let corner = Corner {
                            at,
                            stuff: made,
                            normal: [n(0), n(1), n(2), 0],
                            colour,
                        };
                        let mut add = || {
                            *known.entry(corner).or_insert_with(|| {
                                self.corners.push(corner);
                                self.corners.len() as u32 - 1
                            })
                        };
                        if join == 0.0 {
                            return add();
                        }
                        let cell = v.at.map(|x| (x / join).round() as i32);
                        // Sides that look different ways stay apart, or a small box would lose its corners.
                        let way = corner.normal.map(|n| (n as f32 / 90.0).round() as i8);
                        *cells.entry((cell, way, colour)).or_insert_with(add)
                    })
                    .collect();
                for t in p.indices.as_chunks::<3>().0 {
                    let t = t.map(|i| names[i as usize]);
                    if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
                        self.indices.extend(t);
                    }
                }
            }
            if join > 0.0 {
                // Joining leaves many triangles in the same place.
                let mut all: Vec<[u32; 3]> = self.indices[from as usize..].as_chunks::<3>().0.to_vec();
                all.iter_mut().for_each(|t| t.sort_unstable());
                all.sort_unstable();
                all.dedup();
                self.indices.truncate(from as usize);
                self.indices.extend(all.into_iter().flatten());
            }
            self.levels[level][clear as usize] = from..self.indices.len() as u32;
        }
    }

    /// As one run of bytes, for the disk.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = vec![];
        let mut head: Vec<u32> = [self.min, self.max].concat().iter().map(|v| v.to_bits()).collect();
        head.extend(self.levels.iter().flatten().flat_map(|r| [r.start, r.end]));
        head.extend([self.corners.len() as u32, self.indices.len() as u32]);
        out.extend_from_slice(bytemuck::cast_slice(&head));
        out.extend_from_slice(bytemuck::cast_slice(&self.corners));
        out.extend_from_slice(bytemuck::cast_slice(&self.indices));
        let sum = hash(&out);
        out.extend_from_slice(&sum.to_le_bytes());
        out
    }

    /// `None` for anything that is not exactly what `to_bytes` gives.
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        const HEAD: usize = (6 + LEVELS * 4 + 2) * 4;
        let (data, sum) = data.split_last_chunk::<8>()?;
        if hash(data) != u64::from_le_bytes(*sum) || data.len() < HEAD {
            return None;
        }
        let (head, rest) = data.split_at(HEAD);
        let head: Vec<u32> = head.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
        let (corners, indices) = (head[HEAD / 4 - 2] as usize, head[HEAD / 4 - 1] as usize);
        let split = corners.checked_mul(size_of::<Corner>())?;
        if rest.len() != split.checked_add(indices.checked_mul(4)?)? {
            return None;
        }
        let (a, b) = rest.split_at(split);
        let f = |i: usize| f32::from_bits(head[i]);
        let run = |i: usize| head[6 + i * 2]..head[7 + i * 2];
        let out = Self {
            min: [f(0), f(1), f(2)],
            max: [f(3), f(4), f(5)],
            corners: a
                .as_chunks::<16>()
                .0
                .iter()
                .map(|c| bytemuck::pod_read_unaligned(c))
                .collect(),
            indices: b.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect(),
            levels: std::array::from_fn(|l| [run(l * 2), run(l * 2 + 1)]),
        };
        let sound = out
            .levels
            .iter()
            .flatten()
            .all(|r| r.start <= r.end && r.end as usize <= indices)
            && out.indices.iter().all(|&i| (i as usize) < corners);
        sound.then_some(out)
    }
}

/// Fowler, Noll and Vo's, which gives the same number on every machine.
pub fn hash(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ *b as u64).wrapping_mul(0x100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
