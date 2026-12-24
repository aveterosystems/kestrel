//! A graphics card without a window, for tests and examples.
#![allow(dead_code)]

use std::{
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

use ecad_render::{GpuScene, GpuSheet, Renderer, Scene, SheetRenderer, SheetScene, SheetView, View, three};

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub renderer: Renderer,
    pub sheets: SheetRenderer,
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
        let sheets = SheetRenderer::new(&device, &queue, FORMAT);
        let info = adapter.get_info();
        Some(Self {
            device,
            queue,
            renderer,
            sheets,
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
        let (target, mut encoder) = (
            self.target(size),
            self.device.create_command_encoder(&Default::default()),
        );
        let to = target.create_view(&Default::default());
        self.renderer
            .draw(&self.device, &self.queue, &mut encoder, &to, size, scene, view);
        self.read(target, encoder, size)
    }

    pub fn upload_sheet(&self, scene: SheetScene) -> GpuSheet {
        GpuSheet::new(&self.device, Arc::new(scene)).unwrap()
    }

    pub fn draw_sheet(&mut self, scene: &GpuSheet, view: &SheetView, size: [u32; 2]) -> Picture {
        let (target, mut encoder) = (
            self.target(size),
            self.device.create_command_encoder(&Default::default()),
        );
        let to = target.create_view(&Default::default());
        self.sheets
            .draw(&self.device, &self.queue, &mut encoder, &to, size, scene, view);
        self.read(target, encoder, size)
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
        self.read(target, encoder, size)
    }

    pub fn renderer_3d(&self) -> three::Renderer {
        three::Renderer::new(&self.device, &self.queue, FORMAT)
    }

    fn read(&self, target: wgpu::Texture, mut encoder: wgpu::CommandEncoder, size: [u32; 2]) -> Picture {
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
    pub fn save(&self, path: &Path) {
        let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        let mut e = png::Encoder::new(file, self.size[0], self.size[1]);
        e.set_color(png::ColorType::Rgba);
        e.write_header().unwrap().write_image_data(&self.data).unwrap();
    }

    pub fn load(path: &Path) -> Option<Self> {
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

/// One card for all tests, since some drivers dislike many at once.
pub fn with_gpu(f: impl FnOnce(&mut Gpu)) {
    static GPU: Mutex<Option<Option<Gpu>>> = Mutex::new(None);
    let mut gpu = GPU.lock().unwrap_or_else(PoisonError::into_inner);
    match gpu.get_or_insert_with(Gpu::open) {
        Some(gpu) => f(gpu),
        None => eprintln!("There is no graphics card here, so nothing was drawn."),
    }
}

/// Cards round differently, so a pixel may differ a little anywhere, and a lot in a few places along edges.
pub fn compare(name: &str, new: &Picture) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/pictures")
        .join(name)
        .with_extension("png");
    if std::env::var("PICTURES").is_ok_and(|v| v == "write") {
        new.save(&path);
        return;
    }
    let old = Picture::load(&path).unwrap_or_else(|| panic!("{} is missing", path.display()));
    assert_eq!(old.size, new.size, "{name}");
    let far = |(a, b): (&[u8; 4], &[u8; 4])| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
    let all: Vec<u8> = old
        .data
        .as_chunks()
        .0
        .iter()
        .zip(new.data.as_chunks().0)
        .map(far)
        .collect();
    let share = |least: u8| all.iter().filter(|&&d| d > least).count() as f64 / all.len() as f64;
    if share(8) > 0.01 || share(48) > 0.001 {
        let out = std::env::temp_dir().join(format!("{name}.png"));
        new.save(&out);
        panic!(
            "{name}: {:.2}% of pixels differ, {:.2}% by a lot. The new one is {}",
            share(8) * 100.0,
            share(48) * 100.0,
            out.display()
        );
    }
}
