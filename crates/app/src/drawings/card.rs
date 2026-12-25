//! Getting a scene onto the graphics card without holding up the window.

use std::sync::{
    Arc,
    mpsc::{Receiver, TryRecvError, channel},
};

use ecad_canvas::{Frame, wgpu};
use ecad_render::Colour;
use gpui::{Hsla, Rgba};

/// Something made for the graphics card on another thread, as a large one takes a while.
pub(crate) enum Card<G> {
    Waiting(Receiver<Result<G, String>>),
    Here(G),
    Failed(String),
}

impl<G: Send + 'static> Card<G> {
    pub(crate) fn make(how: impl FnOnce() -> Result<G, String> + Send + 'static) -> Self {
        let (send, receive) = channel();
        std::thread::spawn(move || {
            // Nobody is waiting any more if something else was opened meanwhile.
            let _ = send.send(how());
        });
        Self::Waiting(receive)
    }

    /// Takes it over once it is made.
    pub(super) fn poll(&mut self) {
        let Self::Waiting(r) = self else { return };
        *self = match r.try_recv() {
            Ok(Ok(g)) => Self::Here(g),
            Ok(Err(e)) => Self::Failed(e),
            Err(TryRecvError::Disconnected) => Self::Failed("This could not be drawn.".into()),
            Err(TryRecvError::Empty) => return,
        };
    }
}

/// The scene that is drawn, and what is on the graphics card for it.
pub(super) struct Loaded<S, G>(Option<(wgpu::Device, Arc<S>, Card<G>)>);

impl<S, G> Default for Loaded<S, G> {
    fn default() -> Self {
        Self(None)
    }
}

impl<S: Send + Sync + 'static, G: Send + 'static> Loaded<S, G> {
    /// What there is for a scene. It is made when the scene is another one, or the graphics card.
    pub(crate) fn get(
        &mut self,
        device: &wgpu::Device,
        scene: &Arc<S>,
        make: impl FnOnce(&wgpu::Device, Arc<S>) -> Result<G, String> + Send + 'static,
    ) -> &mut Card<G> {
        let old = self.0.take().filter(|(d, s, _)| d == device && Arc::ptr_eq(s, scene));
        let (_, _, card) = self.0.insert(old.unwrap_or_else(|| {
            let (d, s) = (device.clone(), scene.clone());
            (device.clone(), scene.clone(), Card::make(move || make(&d, s)))
        }));
        card.poll();
        card
    }

    /// Whether it is made, or being made, for this scene.
    pub(crate) fn holds(&self, device: &wgpu::Device, scene: &Arc<S>) -> bool {
        matches!(&self.0, Some((d, s, _)) if d == device && Arc::ptr_eq(s, scene))
    }

    pub(crate) fn here(&self) -> Option<&G> {
        match &self.0 {
            Some((_, _, Card::Here(g))) => Some(g),
            _ => None,
        }
    }

    /// Why it cannot be drawn, if it cannot.
    pub(crate) fn failed(&self) -> Option<&str> {
        match &self.0 {
            Some((_, _, Card::Failed(why))) => Some(why),
            _ => None,
        }
    }
}

pub(crate) fn clear(frame: &mut Frame, [r, g, b, a]: Colour) {
    let [r, g, b, a] = [r, g, b, a].map(f64::from);
    frame.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: frame.target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
}

pub(crate) fn colour(c: Hsla) -> Colour {
    let c = Rgba::from(c);
    [c.r, c.g, c.b, c.a]
}

/// A colour of a drawing as the window takes it.
pub(crate) fn shown([r, g, b, a]: Colour) -> Hsla {
    Rgba { r, g, b, a }.into()
}
