//! A shape as bytes for the cache, and back.

use std::ops::Range;

use super::{Corner, LEVELS, Shape};

/// Numbers in front of the corners: the box, two ends of two runs for each level, and how many corners and indices.
const HEAD: usize = 6 + LEVELS * 4 + 2;

impl Shape {
    /// As one run of bytes, for the disk.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut head: Vec<u32> = [self.min, self.max].concat().iter().map(|v| v.to_bits()).collect();
        head.extend(self.levels.iter().flatten().flat_map(|r| [r.start, r.end]));
        head.extend([self.corners.len() as u32, self.indices.len() as u32]);
        let mut out = bytemuck::cast_slice(&head).to_vec();
        out.extend_from_slice(bytemuck::cast_slice(&self.corners));
        out.extend_from_slice(bytemuck::cast_slice(&self.indices));
        let sum = hash(&out);
        out.extend_from_slice(&sum.to_le_bytes());
        out
    }

    /// `None` for anything that is not exactly what `to_bytes` gives.
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        let (data, sum) = data.split_last_chunk::<8>()?;
        if hash(data) != u64::from_le_bytes(*sum) {
            return None;
        }
        let (head, rest) = data.split_at_checked(HEAD * 4)?;
        let head: Vec<u32> = numbers(head);
        let (corners, indices) = (head[HEAD - 2] as usize, head[HEAD - 1] as usize);
        let split = corners.checked_mul(size_of::<Corner>())?;
        if rest.len() != split.checked_add(indices.checked_mul(4)?)? {
            return None;
        }
        let (corners, indices) = rest.split_at(split);
        let corners = corners.as_chunks::<16>().0.iter();
        let place = |i: usize| f32::from_bits(head[i]);
        let run = |i: usize| head[6 + i * 2]..head[7 + i * 2];
        let out = Self {
            min: [0, 1, 2].map(place),
            max: [3, 4, 5].map(place),
            corners: corners.map(|c| bytemuck::pod_read_unaligned(c)).collect(),
            indices: numbers(indices),
            levels: std::array::from_fn(|l| [run(l * 2), run(l * 2 + 1)]),
        };
        out.is_sound().then_some(out)
    }

    /// Whether every run and every triangle points at something that is there.
    fn is_sound(&self) -> bool {
        let within = |r: &Range<u32>| r.start <= r.end && r.end as usize <= self.indices.len();
        let there = |&i: &u32| (i as usize) < self.corners.len();
        self.levels.iter().flatten().all(within) && self.indices.iter().all(there)
    }
}

fn numbers(bytes: &[u8]) -> Vec<u32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| u32::from_le_bytes(*b))
        .collect()
}

/// Fowler, Noll and Vo's, which gives the same number on every machine.
pub fn hash(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ *b as u64).wrapping_mul(0x100_0000_01b3)
    })
}
