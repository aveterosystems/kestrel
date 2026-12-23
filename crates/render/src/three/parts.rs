//! Finds, reads and places the 3D models of parts.
//!
//! How a model is placed follows KiCad's pcbnew/exporters/step/step_pcb_model.cpp:
//! Copyright (C) 2022 Mark Roszko, 2016 Cirilo Bernardo, 2016-2024 KiCad Developers. GPL-3.0-or-later.

use std::{
    collections::HashMap,
    fmt,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};

use ecad_model::*;
use glam::{DAffine3, DMat3, DVec3};
use wgpu::util::{BufferInitDescriptor, DeviceExt};

use crate::three::shape::{Shape, hash};

/// Goes in the names of files in the cache, so that a change to `Shape` makes new ones.
const VERSION: u32 = 1;

/// One 3D model of a part, where it stands on the board.
#[derive(Clone, Debug)]
pub struct Placed {
    /// A place in the board's footprints.
    pub part: u32,
    /// A place in the scene's list of models.
    pub model: u32,
    /// From the model's own millimetres to those of the scene: from its origin, y down, z up from the middle.
    pub to: DAffine3,
    pub opacity: f32,
}

/// Where a model stands. `lands` are the heights of what it can stand on, above and below, in millimetres.
pub fn place(part: &Footprint, model: &Model3d, origin: Point, lands: [f64; 2]) -> DAffine3 {
    let turn = |angle: f64, axis: fn(f64) -> DMat3| DAffine3::from_mat3(axis(angle.to_radians()));
    let d = part.place.at - origin;
    // KiCad turns with y pointing up, and here it points down.
    let flip = DAffine3::from_scale(DVec3::new(1.0, -1.0, 1.0));
    let below = part.side == Side::Bottom;
    let stand = if below {
        turn(180.0, DMat3::from_rotation_x)
    } else {
        DAffine3::IDENTITY
    };
    let z = lands[below as usize];
    let [rx, ry, rz] = model.rotate;
    DAffine3::from_translation(DVec3::new(to_mm(d.x), to_mm(d.y), z))
        * flip
        * turn(part.place.angle, DMat3::from_rotation_z)
        * stand
        * DAffine3::from_translation(model.offset.into())
        * turn(-rz, DMat3::from_rotation_z)
        * turn(-ry, DMat3::from_rotation_y)
        * turn(-rx, DMat3::from_rotation_x)
        * DAffine3::from_scale(model.scale.into())
}

/// Where to look for models, and where to keep them once read.
#[derive(Clone, Debug, Default)]
pub struct Library {
    /// The folder of the project, for `${KIPRJMOD}` and paths that start from nowhere.
    pub project: PathBuf,
    /// Folders set by the user for names in paths, such as `KICAD10_3DMODEL_DIR`. These win over the environment.
    pub names: HashMap<String, PathBuf>,
    /// Models inside the board file.
    pub inside: HashMap<Arc<str>, Arc<[u8]>>,
    /// A folder outside the project that may be emptied at any time. Without one nothing is kept.
    pub cache: Option<PathBuf>,
}

/// Where KiCad puts its models on each system.
fn installed() -> impl Iterator<Item = PathBuf> {
    let mut all: Vec<PathBuf> = vec![
        "/Applications/KiCad/KiCad.app/Contents/SharedSupport/3dmodels".into(),
        "/usr/share/kicad/3dmodels".into(),
        "/usr/local/share/kicad/3dmodels".into(),
        "/var/lib/flatpak/runtime/org.kicad.KiCad.Library.Packages3D/x86_64/stable/active/files/3dmodels".into(),
    ];
    if let Some(p) = std::env::var_os("ProgramFiles") {
        let versions = ["10.0", "9.0", "8.0"];
        all.extend(versions.map(|v| Path::new(&p).join("KiCad").join(v).join("share/kicad/3dmodels")));
    }
    all.into_iter().filter(|p| p.is_dir())
}

/// Whether a name stands for the models that come with KiCad: `KICAD10_3DMODEL_DIR` and what older versions called it.
fn is_kicads(name: &str) -> bool {
    name == "KISYS3DMOD" || name.starts_with("KICAD") && name.ends_with("_3DMODEL_DIR")
}

enum Found {
    File(PathBuf),
    Inside(Arc<[u8]>),
}

impl Library {
    /// Turns a path as written in a footprint into a file that is there.
    fn find(&self, path: &str) -> Result<Found, String> {
        for start in ["kicad-embed://", "kicad_embed://"] {
            if let Some(name) = path.strip_prefix(start) {
                let data = self.inside.get(name).cloned();
                return data
                    .map(Found::Inside)
                    .ok_or_else(|| format!("{name} is not in the board file."));
            }
        }
        let path = path.replace('\\', "/");
        let named = path.strip_prefix("${").and_then(|p| p.split_once('}'));
        // Before version 5 a name could also stand in front with a colon.
        let named = named.or_else(|| path.strip_prefix(':').and_then(|p| p.split_once(':')));
        let mut tries: Vec<PathBuf> = vec![];
        let rest = match named {
            Some((name, rest)) => {
                let rest = rest.trim_start_matches('/');
                if name == "KIPRJMOD" {
                    tries.push(self.project.join(rest));
                }
                tries.extend(self.names.get(name).map(|p| p.join(rest)));
                tries.extend(std::env::var_os(name).map(|p| Path::new(&p).join(rest)));
                if is_kicads(name) {
                    // An old name may only be set under its new one.
                    let other = self.names.iter().filter(|(n, _)| is_kicads(n));
                    tries.extend(other.map(|(_, p)| p.join(rest)));
                    tries.extend(installed().map(|p| p.join(rest)));
                }
                if tries.is_empty() {
                    return Err(format!("{name} is not set, so its folder is unknown."));
                }
                rest
            }
            None => {
                let plain = Path::new(&path);
                if !plain.is_absolute() {
                    tries.push(self.project.join(plain));
                    tries.extend(
                        self.names
                            .iter()
                            .filter(|(n, _)| is_kicads(n))
                            .map(|(_, p)| p.join(plain)),
                    );
                    tries.extend(installed().map(|p| p.join(plain)));
                }
                tries.push(plain.to_owned());
                &path
            }
        };
        // Old boards name a VRML file that newer libraries only have as STEP.
        for file in &tries {
            for kind in ["", "step", "stp", "STEP", "STP"] {
                let file = if kind.is_empty() {
                    file.clone()
                } else {
                    file.with_extension(kind)
                };
                let end = file.extension().map(|e| e.to_string_lossy().to_lowercase());
                if matches!(end.as_deref(), Some("step" | "stp")) && file.is_file() {
                    return Ok(Found::File(file));
                }
            }
        }
        if tries.iter().any(|f| f.is_file()) {
            return Err("Only STEP models can be read.".into());
        }
        Err(format!(
            "{} was not found.",
            Path::new(rest).file_name().unwrap_or_default().to_string_lossy()
        ))
    }

    /// Reads a model, from the cache if it is there.
    pub(crate) fn read(&self, path: &str) -> Result<Shape, String> {
        let found = self.find(path)?;
        // A file is known by its place, size and age, which saves reading it.
        let name = match &found {
            Found::Inside(data) => hash(data),
            Found::File(file) => {
                let about = std::fs::metadata(file).map_err(|e| e.to_string())?;
                hash(format!("{} {} {:?}", file.display(), about.len(), about.modified().ok()).as_bytes())
            }
        };
        let kept = self
            .cache
            .as_ref()
            .map(|c| c.join(format!("{name:016x}-{VERSION}.shape")));
        if let Some(shape) = kept.as_ref().and_then(|k| Shape::from_bytes(&std::fs::read(k).ok()?)) {
            return Ok(shape);
        }
        let data = match found {
            Found::Inside(data) => data,
            Found::File(file) => std::fs::read(file).map_err(|e| e.to_string())?.into(),
        };
        let shape = catch_unwind(AssertUnwindSafe(|| Shape::read(&data)))
            .map_err(|_| "This model could not be read.".to_owned())?
            .map_err(|e| e.to_string())?;
        if let Some(kept) = kept {
            keep(&kept, &shape.to_bytes());
        }
        Ok(shape)
    }
}

/// Writes a file for the cache. Without it the view only takes longer the next time, so faults do not matter.
// shortcut: nothing ever leaves the cache, about 100 kB for each model used; drop the oldest once it has a limit
fn keep(file: &Path, data: &[u8]) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let Some(folder) = file.parent() else { return };
    let part = folder.join(format!("{}-{}.part", std::process::id(), NEXT.fetch_add(1, Relaxed)));
    // Written aside and then renamed, so that another window never reads half of it.
    let written = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&part, data));
    if written.and_then(|()| std::fs::rename(&part, file)).is_err() {
        let _ = std::fs::remove_file(&part);
    }
}

/// A model that cannot be shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failed {
    /// As written in the footprint.
    pub path: Arc<str>,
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
    pub failed: Vec<Failed>,
}

/// A shape on the graphics card.
pub struct GpuShape {
    pub shape: Shape,
    pub corners: wgpu::Buffer,
    pub indices: wgpu::Buffer,
}

impl GpuShape {
    pub fn new(device: &wgpu::Device, shape: Shape) -> Self {
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&BufferInitDescriptor {
                label: Some("shape"),
                contents: if contents.is_empty() { &[0; 16] } else { contents },
                usage,
            })
        };
        Self {
            corners: buffer(bytemuck::cast_slice(&shape.corners), wgpu::BufferUsages::VERTEX),
            indices: buffer(bytemuck::cast_slice(&shape.indices), wgpu::BufferUsages::INDEX),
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

    pub fn progress(&self) -> Progress {
        self.lock().progress.clone()
    }

    /// All that are there, and how many that is, which only ever grows.
    pub fn ready(&self) -> (usize, Vec<Option<Arc<GpuShape>>>) {
        let inner = self.lock();
        (inner.progress.loaded, inner.shapes.clone())
    }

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
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(2).clamp(1, 12));
        for _ in 0..threads.min(models.len()) {
            let (device, library, wake, next) = (device.clone(), library.clone(), wake.clone(), next.clone());
            let (models, to): (_, Weak<Self>) = (models.clone(), Arc::downgrade(&shapes));
            let work = move || {
                loop {
                    let i = next.fetch_add(1, Relaxed);
                    let Some((path, part)) = models.get(i) else { return };
                    if to.strong_count() == 0 {
                        return;
                    }
                    let shape = library.read(path).map(|s| Arc::new(GpuShape::new(&device, s)));
                    let Some(to) = to.upgrade() else { return };
                    let mut inner = to.lock();
                    inner.progress.waiting -= 1;
                    match shape {
                        Ok(shape) => {
                            inner.progress.loaded += 1;
                            inner.shapes[i] = Some(shape);
                        }
                        Err(why) => inner.progress.failed.push(Failed {
                            path: path.clone(),
                            why,
                            part: *part,
                        }),
                    }
                    drop(inner);
                    drop(to);
                    wake();
                }
            };
            // Without a thread the parts stay away, and the rest of the view still works.
            let _ = std::thread::Builder::new().name("3D models".into()).spawn(work);
        }
        shapes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_are_found_by_every_kind_of_path() {
        let root = std::env::temp_dir().join(format!("ecad-library-{}", std::process::id()));
        for (file, text) in [
            ("board/own.step", "bad"),
            ("board/old.wrl", "#VRML"),
            ("lib/R.3dshapes/R1.step", "bad"),
        ] {
            let file = root.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let library = Library {
            project: root.join("board"),
            names: [
                ("KICAD10_3DMODEL_DIR".to_owned(), root.join("lib")),
                ("MINE".to_owned(), root.join("lib/R.3dshapes")),
            ]
            .into(),
            inside: [(Arc::from("in.step"), Arc::from(&b"bad"[..]))].into(),
            cache: None,
        };
        let file = |path: &str| match library.find(path) {
            Ok(Found::File(p)) => Ok(p.strip_prefix(&root).unwrap().to_owned()),
            Ok(Found::Inside(_)) => Ok("inside".into()),
            Err(e) => Err(e),
        };
        let r1 = Ok(PathBuf::from("lib/R.3dshapes/R1.step"));
        assert_eq!(file("${KICAD10_3DMODEL_DIR}/R.3dshapes/R1.step"), r1);
        assert_eq!(file("${KICAD6_3DMODEL_DIR}/R.3dshapes/R1.wrl"), r1);
        assert_eq!(file("${KISYS3DMOD}\\R.3dshapes\\R1.wrl"), r1);
        assert_eq!(file("R.3dshapes/R1.wrl"), r1);
        assert_eq!(file(":MINE:R1.step"), r1);
        assert_eq!(file("${KIPRJMOD}/own.step"), Ok("board/own.step".into()));
        assert_eq!(file("own.step"), Ok("board/own.step".into()));
        assert_eq!(file("kicad-embed://in.step"), Ok("inside".into()));
        assert_eq!(
            file("kicad-embed://x.step"),
            Err("x.step is not in the board file.".into())
        );
        assert_eq!(
            file("${NOWHERE_AT_ALL}/a.step"),
            Err("NOWHERE_AT_ALL is not set, so its folder is unknown.".into())
        );
        assert_eq!(file("${KIPRJMOD}/none.step"), Err("none.step was not found.".into()));
        assert_eq!(file("old.wrl"), Err("Only STEP models can be read.".into()));
        // A damaged file is a fault to report, wherever it is.
        assert!(library.read("own.step").is_err() && library.read("kicad-embed://in.step").is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
