//! Brings all models of a scene to the graphics card, on threads of its own.

use std::{
    fmt,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
    thread,
};

use super::Library;
use crate::{gpu::buffer, three::shape::Shape};

/// A model that cannot be shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failed {
    /// As written in the footprint.
    pub path: Arc<str>,
    /// A sentence for the user.
    pub why: String,
    /// The first part that wanted it, as a place in the board's footprints.
    pub part: u32,
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.why)
    }
}

/// How far the loading of models is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub loaded: usize,
    pub waiting: usize,
    /// Those that never will be.
    pub failed: Vec<Failed>,
}

/// A shape on the graphics card.
pub struct GpuShape {
    pub shape: Shape,
    pub corners: wgpu::Buffer,
    pub indices: wgpu::Buffer,
}

impl GpuShape {
    /// Copies a shape to the graphics card.
    pub fn new(device: &wgpu::Device, shape: Shape) -> Self {
        Self {
            corners: buffer(device, &shape.corners, wgpu::BufferUsages::VERTEX),
            indices: buffer(device, &shape.indices, wgpu::BufferUsages::INDEX),
            shape,
        }
    }
}

#[derive(Default)]
struct Inner {
    /// One for each model of the scene, once it is there.
    shapes: Vec<Option<Arc<GpuShape>>>,
    progress: Progress,
}

/// The models of one scene as they arrive. Loading stops when this is dropped.
#[derive(Default)]
pub struct Shapes(Mutex<Inner>);

impl Shapes {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How far the loading is.
    pub fn progress(&self) -> Progress {
        self.lock().progress.clone()
    }

    /// One for each model, once it is there.
    pub fn ready(&self) -> Vec<Option<Arc<GpuShape>>> {
        self.lock().shapes.clone()
    }

    /// How many are there, which only ever grows.
    pub fn loaded(&self) -> usize {
        self.lock().progress.loaded
    }

    /// Starts to read `models` on threads of its own. `wake` runs after each one, on any of those threads.
    pub fn load(
        device: &wgpu::Device,
        library: Library,
        models: &[(Arc<str>, u32)],
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Arc<Self> {
        let shapes = Arc::new(Self(Mutex::new(Inner {
            shapes: vec![None; models.len()],
            progress: Progress {
                waiting: models.len(),
                ..Default::default()
            },
        })));
        let models: Arc<[_]> = models.into();
        let (library, wake, next) = (Arc::new(library), Arc::new(wake), Arc::new(AtomicUsize::new(0)));
        // Two are left for the window and the graphics driver.
        let threads = thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(2).clamp(1, 12));
        for _ in 0..threads.min(models.len()) {
            let job = Job {
                device: device.clone(),
                library: library.clone(),
                models: models.clone(),
                next: next.clone(),
                to: Arc::downgrade(&shapes),
            };
            let wake = wake.clone();
            // Without a thread the parts stay away, and the rest of the view still works.
            let _ = thread::Builder::new().name("3D models".into()).spawn(move || {
                while job.one().is_some() {
                    wake();
                }
            });
        }
        shapes
    }

    fn arrived(&self, place: usize, shape: Result<Arc<GpuShape>, Failed>) {
        let mut inner = self.lock();
        inner.progress.waiting -= 1;
        match shape {
            Ok(shape) => {
                inner.progress.loaded += 1;
                inner.shapes[place] = Some(shape);
            }
            Err(failed) => inner.progress.failed.push(failed),
        }
    }
}

/// What one thread needs to load models until none is left.
struct Job {
    device: wgpu::Device,
    library: Arc<Library>,
    /// Paths as written, and the first part that uses each.
    models: Arc<[(Arc<str>, u32)]>,
    /// The first that no thread has taken yet.
    next: Arc<AtomicUsize>,
    to: Weak<Shapes>,
}

impl Job {
    /// Loads one more. `None` when none is left, or when nobody wants them any more.
    fn one(&self) -> Option<()> {
        let i = self.next.fetch_add(1, Relaxed);
        let (path, part) = self.models.get(i)?;
        if self.to.strong_count() == 0 {
            return None;
        }
        let shape = self.library.read(path);
        let shape = shape.map(|s| Arc::new(GpuShape::new(&self.device, s)));
        let failed = |why| Failed {
            path: path.clone(),
            why,
            part: *part,
        };
        self.to.upgrade()?.arrived(i, shape.map_err(failed));
        Some(())
    }
}
