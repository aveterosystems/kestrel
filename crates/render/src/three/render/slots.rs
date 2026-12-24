//! The numbers each thing in a channel goes by, all in one buffer with a place for each.

use std::num::NonZeroU64;

use bytemuck::bytes_of;

use super::{Renderer, layouts::Layouts};
use crate::{
    gpu::{buffer, uniform},
    three::frame::{Frame, Job, Plan, Rows, Slot},
};

/// The distance between two places, which every graphics card can do.
const STRIDE: u64 = 256;

pub(super) struct Slots {
    pub buffer: wgpu::Buffer,
    pub bind: wgpu::BindGroup,
}

/// Where things other than the jobs have their places.
pub(super) struct Places {
    /// What barrels go by.
    pub tubes: usize,
    pub marks: usize,
    pub results: usize,
}

impl Slots {
    /// Room for a few draws.
    pub fn new(device: &wgpu::Device, layouts: &Layouts) -> Self {
        Self::on(device, layouts, uniform(device, 4 * STRIDE))
    }

    /// Some that never change.
    pub fn fixed(device: &wgpu::Device, layouts: &Layouts, all: &[Slot]) -> Self {
        Self::on(
            device,
            layouts,
            buffer(device, &bytes(all), wgpu::BufferUsages::UNIFORM),
        )
    }

    fn on(device: &wgpu::Device, layouts: &Layouts, buffer: wgpu::Buffer) -> Self {
        Self {
            bind: layouts.bind_slots(device, one(&buffer)),
            buffer,
        }
    }

    /// The first of them. A place moves on from there.
    pub fn resource(&self) -> wgpu::BindingResource<'_> {
        one(&self.buffer)
    }
}

/// How far a place is into the buffer, as it is given when binding.
pub(super) fn place(index: usize) -> [u32; 1] {
    [(index as u64 * STRIDE) as u32]
}

fn one(buffer: &wgpu::Buffer) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::Buffer(wgpu::BufferBinding {
        buffer,
        offset: 0,
        size: NonZeroU64::new(size_of::<Slot>() as u64),
    })
}

fn bytes(all: &[Slot]) -> Vec<u8> {
    let mut out = vec![0u8; all.len() * STRIDE as usize];
    for (to, slot) in out.chunks_mut(STRIDE as usize).zip(all) {
        to[..size_of::<Slot>()].copy_from_slice(bytes_of(slot));
    }
    out
}

impl Renderer {
    /// Writes what everything goes by: the jobs of the plan, those of the rows, barrels, marks and results.
    pub(super) fn write_slots(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        plan: &Plan,
        rows: Option<&Rows>,
        frame: &Frame,
    ) -> Places {
        let of = |job: &Job| job.1;
        let mut all: Vec<Slot> = plan.jobs.iter().map(of).collect();
        all.extend(rows.iter().flat_map(|r| r.jobs.iter().map(of)));
        let tubes = all.len();
        all.push(frame.tubes());
        let marks = all.len();
        for mark in self.marked.iter().flat_map(|m| &m.flat) {
            all.push(Slot {
                paint: if mark.selected {
                    [1.0, 0.0, 0.0, 0.0]
                } else {
                    [0.0, 1.0, 0.0, 0.0]
                },
                kinds: [1.0; 8],
                z: frame.mark_height(mark.copper, mark.side),
                ..Default::default()
            });
        }
        let results = all.len();
        all.extend(plan.paints.iter().flat_map(|p| &p.runs).map(|r| r.0));
        let bytes = bytes(&all);
        let size = bytes.len() as u64;
        if size > self.slots.buffer.size() {
            self.slots = Slots::on(device, &self.layouts, uniform(device, size.next_power_of_two()));
            self.room = None;
        }
        queue.write_buffer(&self.slots.buffer, 0, &bytes);
        Places { tubes, marks, results }
    }
}
