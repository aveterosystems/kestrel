//! A graphics card without a window, for tests and examples.
#![allow(dead_code)]

use std::sync::Arc;

use ecad_render::{GpuScene, Renderer, Scene, View, three};

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub renderer: Renderer,
    pub name: String,
}

pub struct Picture {
    pub size: [u32; 2],
    /// Four bytes for each pixel.
    pub data: Vec<u8>,
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

impl Gpu {
    /// `None` where there is no graphics card, as on some build machines.
    pub fn open() -> Option<Self> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .ok()?;
        let wanted =
            adapter.features() & (wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);
        let desc = wgpu::DeviceDescriptor {
            required_features: wanted,
            required_limits: wgpu::Limits {
                max_buffer_size: adapter.limits().max_buffer_size,
                ..Default::default()
            },
            ..Default::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&desc)).ok()?;
        let renderer = Renderer::new(&device, &queue, FORMAT);
        let info = adapter.get_info();
        Some(Self {
            device,
            queue,
            renderer,
            name: format!("{} ({:?})", info.name, info.backend),
        })
    }

    pub fn upload(&self, scene: Scene) -> GpuScene {
        GpuScene::new(&self.device, &self.queue, Arc::new(scene)).unwrap()
    }

    pub fn target(&self, size: [u32; 2]) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    pub fn wait(&self) {
        self.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    }

    pub fn draw(&mut self, scene: &GpuScene, view: &View, size: [u32; 2]) -> Picture {
        let target = self.target(size);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let to = target.create_view(&Default::default());
        self.renderer
            .draw(&self.device, &self.queue, &mut encoder, &to, size, scene, view);
        self.read(encoder, &target)
    }

    /// The same for the 3D view.
    pub fn draw_3d(
        &self,
        r: &mut three::Renderer,
        scene: &three::GpuScene,
        view: &three::View,
        size: [u32; 2],
    ) -> Picture {
        let target = self.target(size);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let to = target.create_view(&Default::default());
        r.draw(&self.device, &self.queue, &mut encoder, &to, size, scene, view);
        self.read(encoder, &target)
    }

    pub fn renderer_3d(&self) -> three::Renderer {
        three::Renderer::new(&self.device, &self.queue, FORMAT)
    }

    fn read(&self, mut encoder: wgpu::CommandEncoder, target: &wgpu::Texture) -> Picture {
        let size = [target.width(), target.height()];
        let row = (size[0] * 4).next_multiple_of(256);
        let out = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: row as u64 * size[1] as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &out,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            target.size(),
        );
        self.queue.submit([encoder.finish()]);
        out.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.wait();
        let data = out.slice(..).get_mapped_range().unwrap();
        let rows = data
            .chunks(row as usize)
            .flat_map(|r| r[..size[0] as usize * 4].to_vec());
        Picture {
            size,
            data: rows.collect(),
        }
    }
}

impl Picture {
    pub fn save(&self, path: &std::path::Path) {
        let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        let mut e = png::Encoder::new(file, self.size[0], self.size[1]);
        e.set_color(png::ColorType::Rgba);
        e.write_header().unwrap().write_image_data(&self.data).unwrap();
    }

    pub fn load(path: &std::path::Path) -> Option<Self> {
        let mut r = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?))
            .read_info()
            .ok()?;
        let mut data = vec![0; r.output_buffer_size()?];
        let info = r.next_frame(&mut data).ok()?;
        Some(Self {
            size: [info.width, info.height],
            data,
        })
    }
}
