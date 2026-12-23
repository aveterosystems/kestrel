//! Times a flight over a drawing, on the processor and on the graphics card.

use std::time::Instant;

use ecad_model::*;
use ecad_render::Camera;

use super::gpu::Gpu;

const FRAMES: usize = 300;
const ROUNDS: usize = 6;

pub struct Timer {
    set: wgpu::QuerySet,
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
        let whole = Camera::fit(area, size, 40.0, false);
        let timed = gpu
            .device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);
        let target = gpu.target(size).create_view(&Default::default());
        let r = area;
        // Each picture is drawn several times and the best counts, so other work on the machine is left out.
        // The worst of them all is printed too.
        let (mut cpu, mut card) = (vec![f64::MAX; FRAMES], vec![f64::MAX; FRAMES]);
        let mut noisy = (0.0f64, 0.0f64);
        let mut across = vec![0.0; FRAMES];
        for round in 0..ROUNDS {
            for frame in 0..FRAMES {
                // From the whole board down to 1 mm across and back, over a path that crosses all of it.
                let t = frame as f64 / FRAMES as f64;
                let depth = (1.0 - (t * 6.0 * std::f64::consts::TAU).cos()) / 2.0;
                let deepest = size[0] as f64 / 1e6;
                let mut camera = whole;
                camera.scale = whole.scale * (deepest / whole.scale).powf(depth);
                camera.centre = [
                    r.min.x as f64 + (r.max.x - r.min.x) as f64 * (0.5 + 0.45 * (t * 23.0).sin()),
                    r.min.y as f64 + (r.max.y - r.min.y) as f64 * (0.5 + 0.45 * (t * 17.0).cos()),
                ];
                let time = (round * FRAMES + frame) as f64 / 120.0;
                across[frame] = size[0] as f64 / camera.scale / 1e6;
                let start = Instant::now();
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                if timed {
                    encoder.write_timestamp(&self.set, 0);
                }
                draw(gpu, &mut encoder, &target, camera, time);
                if timed {
                    encoder.write_timestamp(&self.set, 1);
                    encoder.resolve_query_set(&self.set, 0..2, &self.resolved, 0);
                    encoder.copy_buffer_to_buffer(&self.resolved, 0, &self.read, 0, 16);
                }
                gpu.queue.submit([encoder.finish()]);
                let took = start.elapsed().as_secs_f64() * 1e3;
                let drawn = if timed {
                    self.read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
                    gpu.wait();
                    let ticks: Vec<u64> =
                        bytemuck::pod_collect_to_vec(&self.read.slice(..).get_mapped_range().unwrap());
                    self.read.unmap();
                    ticks[1].saturating_sub(ticks[0]) as f64 * gpu.queue.get_timestamp_period() as f64 / 1e6
                } else {
                    gpu.wait();
                    start.elapsed().as_secs_f64() * 1e3 - took
                };
                noisy = (noisy.0.max(took), noisy.1.max(drawn));
                (cpu[frame], card[frame]) = (cpu[frame].min(took), card[frame].min(drawn));
            }
        }
        let worst = (0..FRAMES).max_by(|&a, &b| card[a].total_cmp(&card[b])).unwrap_or(0);
        println!("{name}, slowest with {:.1} mm across", across[worst]);
        println!(
            "  processor                     {}, {:.1} ms with noise",
            spread(cpu),
            noisy.0
        );
        println!(
            "  graphics card                 {}, {:.1} ms with noise",
            spread(card),
            noisy.1
        );
    }
}

/// Middle, 99th of a hundred, and worst.
pub fn spread(mut all: Vec<f64>) -> String {
    all.sort_by(f64::total_cmp);
    let at = |share: f64| all[((all.len() - 1) as f64 * share) as usize];
    format!("{:5.2} / {:5.2} / {:5.2} ms", at(0.5), at(0.99), at(1.0))
}
