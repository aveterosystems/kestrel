//! A step on one sheet of the schematic.

use std::sync::Arc;

use ecad_canvas::wgpu::{Device, Queue};
use ecad_compare::passage::SheetPassage;
use ecad_model::{Schematic, Sheet};
use ecad_nets::Nets;
use ecad_render::{GpuSheet, SheetScene, SheetStyle};

use super::Reel;
use crate::design::drafted::patched;

/// A sheet, and the schematic after it with the use of the sheet there that is on show.
pub(crate) struct SheetStep {
    pub before: Arc<Sheet>,
    pub after: Arc<Schematic>,
    pub instance: usize,
    pub style: SheetStyle,
}

pub(crate) struct SheetReel {
    scene: Arc<SheetScene>,
    whole: GpuSheet,
    passage: Option<SheetPassage>,
    /// What is on show on the way. `None` once it is over.
    now: Option<GpuSheet>,
}

impl Reel for SheetReel {
    type Step = SheetStep;

    fn make(step: SheetStep, device: &Device, _: &Queue) -> Result<Self, String> {
        let instance = step.after.instances.get(step.instance);
        let sheet = instance.and_then(|instance| step.after.sheets.get(instance.sheet));
        let sheet = sheet.ok_or("The sheet is gone.")?;
        let nets = Arc::new(Nets::build(&step.after));
        let scene = SheetScene::styled(&step.after, step.instance, &nets, step.style).ok_or("The sheet is empty.")?;
        let scene = Arc::new(scene);
        let whole = GpuSheet::new(device, scene.clone()).map_err(|why| why.to_string())?;
        let mut reel = Self {
            scene,
            whole,
            passage: SheetPassage::new(&step.before, sheet),
            now: None,
        };
        reel.now = reel.at(0., device);
        Ok(reel)
    }

    fn joined(first: SheetStep, second: SheetStep) -> SheetStep {
        // The user may have gone to another sheet in between.
        let is_same = first.before.uuid == second.before.uuid;
        SheetStep {
            before: if is_same { first.before } else { second.before },
            ..second
        }
    }

    fn go_to(&mut self, seconds: f64, device: &Device, _: &Queue) {
        self.now = self.at(seconds, device);
    }

    fn is_over(&self) -> bool {
        self.now.is_none()
    }
}

impl SheetReel {
    /// The sheet as it is in the end.
    pub(crate) fn scene(&self) -> &Arc<SheetScene> {
        &self.scene
    }

    pub(crate) fn sheet(&self) -> &GpuSheet {
        self.now.as_ref().unwrap_or(&self.whole)
    }

    fn at(&self, seconds: f64, device: &Device) -> Option<GpuSheet> {
        let passage = self.passage.as_ref().filter(|passage| seconds < passage.seconds())?;
        let mut schematic = self.scene.schematic.clone();
        let sheet = schematic.instances.get(self.scene.instance)?.sheet;
        Arc::make_mut(&mut schematic.sheets)[sheet] = Arc::new(passage.at(seconds));
        let scene = patched(&self.scene, &schematic, self.scene.instance)?;
        self.whole.followed(device, &scene)
    }
}
