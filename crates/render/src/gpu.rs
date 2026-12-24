//! Buffers, pictures and passes on the graphics card, as every renderer needs them.

use std::{fmt, num::NonZeroU64, panic::resume_unwind, thread};

use bytemuck::{Pod, cast_slice};
use wgpu::util::{BufferInitDescriptor, DeviceExt, TextureDataOrder};

/// The drawing needs a larger buffer than this graphics card allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLarge {
    pub bytes: u64,
    pub limit: u64,
}

impl fmt::Display for TooLarge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "This drawing needs {} MB in one piece on the graphics card, which allows {} MB.",
            self.bytes >> 20,
            self.limit >> 20
        )
    }
}

impl std::error::Error for TooLarge {}

impl TooLarge {
    /// An error if any of the sizes is more than this graphics card allows in one buffer.
    pub(crate) fn check(device: &wgpu::Device, sizes: &[usize]) -> Result<(), Self> {
        let limit = device.limits().max_buffer_size;
        let mut sizes = sizes.iter().map(|&bytes| bytes as u64);
        match sizes.find(|&bytes| bytes > limit) {
            Some(bytes) => Err(Self { bytes, limit }),
            None => Ok(()),
        }
    }
}

/// A buffer that holds `data` for good.
pub(crate) fn buffer<T: Pod>(device: &wgpu::Device, data: &[T], usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer_init(&BufferInitDescriptor {
        label: None,
        // An empty buffer cannot be bound.
        contents: if data.is_empty() { &[0; 64] } else { cast_slice(data) },
        usage,
    })
}

/// A buffer for the numbers a program reads, written before each frame.
pub(crate) fn uniform(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// A picture of one byte for each pixel: width, height and layers.
pub(crate) fn picture(device: &wgpu::Device, queue: &wgpu::Queue, size: [u32; 3], data: &[u8]) -> wgpu::Texture {
    let desc = wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: size[2],
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    };
    device.create_texture_with_data(queue, &desc, TextureDataOrder::LayerMajor, data)
}

/// A picture to draw into, for programs to read later: width, height and layers.
pub(crate) fn canvas(device: &wgpu::Device, size: [u32; 3], format: wgpu::TextureFormat) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: size[2],
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// A buffer written anew when what it holds changes.
pub(crate) struct Stream {
    pub buffer: wgpu::Buffer,
    pub len: u32,
}

impl Stream {
    /// An empty one.
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            buffer: Self::room(device, 4096),
            len: 0,
        }
    }

    fn room(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Replaces what it holds, and makes more room if that is needed.
    pub fn write<T: Pod>(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, data: &[T]) {
        let most = (device.limits().max_buffer_size / 2) as usize / size_of::<T>();
        let data = &data[..data.len().min(most)];
        let bytes: &[u8] = cast_slice(data);
        if bytes.len() as u64 > self.buffer.size() {
            self.buffer = Self::room(device, (bytes.len() as u64).next_power_of_two());
        }
        queue.write_buffer(&self.buffer, 0, bytes);
        self.len = data.len() as u32;
    }
}

/// A picture of four whole numbers for each place, in rows of `wide`.
pub(crate) fn numbers(device: &wgpu::Device, queue: &wgpu::Queue, wide: u32, data: &[[i16; 4]]) -> wgpu::Texture {
    let desc = wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: wide,
            height: data.len() as u32 / wide,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Sint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    };
    device.create_texture_with_data(queue, &desc, TextureDataOrder::LayerMajor, cast_slice(data))
}

pub(crate) fn globals_binding(binding: u32, size: u64, dynamic: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: NonZeroU64::new(size),
        },
        count: None,
    }
}

pub(crate) fn picture_binding(binding: u32, array: bool, smooth: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: smooth },
            view_dimension: if array {
                wgpu::TextureViewDimension::D2Array
            } else {
                wgpu::TextureViewDimension::D2
            },
            multisampled: false,
        },
        count: None,
    }
}

pub(crate) fn numbers_binding(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Sint,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        ..picture_binding(binding, false, false)
    }
}

pub(crate) fn sampler_binding(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

pub(crate) fn array_view(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

/// One layer of a picture alone, at one of its sizes.
pub(crate) fn layer_view(texture: &wgpu::Texture, layer: u32, level: u32) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2),
        base_array_layer: layer,
        array_layer_count: Some(1),
        base_mip_level: level,
        mip_level_count: Some(1),
        ..Default::default()
    })
}

/// Binds things to their numbers in a group.
pub(crate) fn bind<'a>(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    all: impl IntoIterator<Item = (u32, wgpu::BindingResource<'a>)>,
) -> wgpu::BindGroup {
    let entry = |(binding, resource)| wgpu::BindGroupEntry { binding, resource };
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &all.into_iter().map(entry).collect::<Vec<_>>(),
    })
}

/// What a buffer of corners or instances holds.
pub(crate) type VertexBuffer = Option<wgpu::VertexBufferLayout<'static>>;

pub(crate) const fn vertices<T>(
    step_mode: wgpu::VertexStepMode,
    attributes: &'static [wgpu::VertexAttribute],
) -> VertexBuffer {
    Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<T>() as u64,
        step_mode,
        attributes,
    })
}

/// Starts a pass that draws into one picture.
pub(crate) fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

/// Starts a pass that draws into one picture with nothing on it.
pub(crate) fn begin_clear<'a>(encoder: &'a mut wgpu::CommandEncoder, view: &wgpu::TextureView) -> wgpu::RenderPass<'a> {
    begin(encoder, view, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT))
}

/// Makes things on a thread each, for work that mostly waits, such as for the system to compile a program.
/// A panic on one of them goes on in the caller.
pub(crate) fn together<T: Send, R: Send, const N: usize>(all: [T; N], make: impl Fn(T) -> R + Sync) -> [R; N] {
    let make = &make;
    thread::scope(|scope| {
        all.map(|one| scope.spawn(move || make(one)))
            .map(|thread| thread.join().unwrap_or_else(|panic| resume_unwind(panic)))
    })
}
