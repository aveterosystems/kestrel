//! Times a flight over a drawing, on the processor and on the graphics card.
#![allow(dead_code)]

use std::time::Instant;

use ecad_model::*;
use ecad_render::Camera;

use super::gpu::Gpu;

const FRAMES: usize = 300;
const ROUNDS: usize = 6;

/// Two times on the card's own clock.
pub struct Timer {
    pub set: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    read: wgpu::Buffer,
}

impl Timer {
    pub fn new(device: &wgpu::Device) -> Self {
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            set: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: None,
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            }),
            resolved: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            read: buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST),
        }
    }

    /// How long the card took between the two times written to `set`, in milliseconds.
    pub fn read(&self, gpu: &Gpu) -> f64 {
        // Apart from the picture, or Metal reads the times before the last one is there.
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        self.resolve(&mut encoder);
        gpu.queue.submit([encoder.finish()]);
        self.took(gpu)
    }

    fn resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.resolve_query_set(&self.set, 0..2, &self.resolved, 0);
        encoder.copy_buffer_to_buffer(&self.resolved, 0, &self.read, 0, 16);
    }

    fn took(&self, gpu: &Gpu) -> f64 {
        self.read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        gpu.wait();
        let ticks: Vec<u64> = bytemuck::pod_collect_to_vec(&self.read.slice(..).get_mapped_range().unwrap());
        self.read.unmap();
        ticks[1].saturating_sub(ticks[0]) as f64 * gpu.queue.get_timestamp_period() as f64 / 1e6
    }

    /// Flies over `area` from the whole of it to very near and back, and prints how long the frames took.
    /// `draw` gets the camera and the time in seconds.
    pub fn frames(
        &self,
        gpu: &mut Gpu,
        name: &str,
        size: [u32; 2],
        area: Rect,
        mut draw: impl FnMut(&mut Gpu, &mut wgpu::CommandEncoder, &wgpu::TextureView, Camera, f64),
    ) {
        let target = gpu.target(size).create_view(&Default::default());
        // Each picture is drawn several times and the best counts, so other work on the machine is left out.
        // The worst of them all is printed too.
        let (mut cpu, mut card) = (vec![f64::MAX; FRAMES], vec![f64::MAX; FRAMES]);
        let mut noisy = (0.0f64, 0.0f64);
        for round in 0..ROUNDS {
            for frame in 0..FRAMES {
                let camera = flight(area, size, frame);
                let time = (round * FRAMES + frame) as f64 / 120.0;
                let (took, drawn) = self.frame(gpu, |gpu, encoder| draw(gpu, encoder, &target, camera, time));
                noisy = (noisy.0.max(took), noisy.1.max(drawn));
                (cpu[frame], card[frame]) = (cpu[frame].min(took), card[frame].min(drawn));
            }
        }
        let worst = (0..FRAMES).max_by(|&a, &b| card[a].total_cmp(&card[b])).unwrap_or(0);
        let across = size[0] as f64 / flight(area, size, worst).scale / 1e6;
        println!("{name}, slowest with {across:.1} mm across");
        let print = |what, all, noisy| println!("  {what:29} {}, {noisy:.1} ms with noise", spread(all));
        print("processor", cpu, noisy.0);
        print("graphics card", card, noisy.1);
    }

    /// Milliseconds of the processor and of the card for one picture.
    fn frame(&self, gpu: &mut Gpu, draw: impl FnOnce(&mut Gpu, &mut wgpu::CommandEncoder)) -> (f64, f64) {
        let timed = gpu
            .device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);
        let start = Instant::now();
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        if timed {
            encoder.write_timestamp(&self.set, 0);
        }
        draw(gpu, &mut encoder);
        if timed {
            encoder.write_timestamp(&self.set, 1);
            self.resolve(&mut encoder);
        }
        gpu.queue.submit([encoder.finish()]);
        let took = ms(start);
        if timed {
            return (took, self.took(gpu));
        }
        gpu.wait();
        (took, ms(start) - took)
    }
}

/// From the whole area down to 1 mm across and back, over a path that crosses all of it.
fn flight(area: Rect, size: [u32; 2], frame: usize) -> Camera {
    let t = frame as f64 / FRAMES as f64;
    let depth = (1.0 - (t * 6.0 * std::f64::consts::TAU).cos()) / 2.0;
    let deepest = size[0] as f64 / 1e6;
    let mut camera = Camera::fit(area, size, 40.0, false);
    camera.scale *= (deepest / camera.scale).powf(depth);
    let on = |a: Nm, b: Nm, s: f64| a as f64 + (b - a) as f64 * (0.5 + 0.45 * s);
    camera.centre = [
        on(area.min.x, area.max.x, (t * 23.0).sin()),
        on(area.min.y, area.max.y, (t * 17.0).cos()),
    ];
    camera
}

/// Milliseconds since then.
pub fn ms(from: Instant) -> f64 {
    from.elapsed().as_secs_f64() * 1e3
}

/// Middle, 99th of a hundred, and worst.
pub fn spread(mut all: Vec<f64>) -> String {
    all.sort_by(f64::total_cmp);
    let at = |share: f64| all[((all.len() - 1) as f64 * share) as usize];
    format!("{:5.2} / {:5.2} / {:5.2} ms", at(0.5), at(0.99), at(1.0))
}
