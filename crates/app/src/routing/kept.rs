//! What everything on the layer asks of the tracks on their way. It is worked out away from the interface, and once
//! more whenever the tracks change to another layer or width or push something aside.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Weak},
};

use ecad_edit::Item as Gone;
use ecad_model::{LayerId, NetId, Nm};
use ecad_render::Shading;
use ecad_route::{Asking, Kept, Laid, Preview, World, kept_clear};
use gpui::{AppContext, Context, Task};

use super::{UnderWay, shading::shading};
use crate::workspace::Workspace;

/// What was worked out last, and what is being worked out.
#[derive(Default)]
pub(super) struct KeptClear {
    /// Without an answer when there was a fault in it, so that it isn't tried again with every move.
    made: Option<(Wanted, Option<Made>)>,
    making: Option<Task<()>>,
}

struct Made {
    kept: Vec<Kept>,
    shading: Arc<Shading>,
}

/// What the answer depends on.
#[derive(Clone)]
struct Wanted {
    /// Not kept alive, as a large board takes a while to let go of.
    world: Weak<World>,
    asking: Asking,
    /// What the tracks push aside, and where that comes.
    gone: Vec<Gone>,
    pushed: Laid,
}

impl Wanted {
    /// Whether it is about the same tracks. What they push aside changes with every move, and the answer before that
    /// does until the new one is there.
    fn is_of_same_tracks(&self, other: &Self) -> bool {
        self.world.ptr_eq(&other.world) && self.asking == other.asking
    }

    fn is_same(&self, other: &Self) -> bool {
        self.is_of_same_tracks(other) && self.gone == other.gone && self.pushed == other.pushed
    }

    fn work_out(&self) -> Option<Made> {
        let kept = kept_clear(&self.world.upgrade()?, &self.asking, &self.gone, &self.pushed);
        let shading = Arc::new(shading(&kept));
        Some(Made { kept, shading })
    }
}

impl Workspace {
    /// Works it out for the tracks on their way, unless that is known or on its way itself.
    pub(super) fn work_out_kept(&mut self, cx: &mut Context<Self>) {
        let Some(wanted) = self.kept_wanted() else { return };
        let kept = &mut self.routing.kept;
        let is_known = kept.made.as_ref().is_some_and(|(made, _)| made.is_same(&wanted));
        if is_known || kept.making.is_some() {
            return;
        }
        let asked = wanted.clone();
        // A fault in this must not take down the board that is open.
        let work = move || catch_unwind(AssertUnwindSafe(|| asked.work_out()));
        let made = cx.background_spawn(async move { work() });
        kept.making = Some(cx.spawn(async move |this, cx| {
            let made = made.await.ok().flatten();
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                this.routing.kept = KeptClear {
                    made: Some((wanted, made)),
                    making: None,
                };
                cx.notify();
                // The tracks may have gone on in the meantime.
                this.work_out_kept(cx);
            });
        }));
    }

    /// What there is to keep clear of now, and for which tracks.
    pub(super) fn kept_clear(&self) -> Option<(&Asking, &[Kept])> {
        let (made, all) = self.kept_now()?;
        Some((&made.asking, &all.kept))
    }

    /// The same to be drawn.
    pub(super) fn kept_shading(&self) -> Option<Arc<Shading>> {
        Some(self.kept_now()?.1.shading.clone())
    }

    fn kept_now(&self) -> Option<(&Wanted, &Made)> {
        let (made, all) = self.routing.kept.made.as_ref()?;
        let is_of_these = made.is_of_same_tracks(&self.kept_wanted()?);
        Some((made, all.as_ref().filter(|_| is_of_these)?))
    }

    /// `None` while no tracks are on their way.
    fn kept_wanted(&self) -> Option<Wanted> {
        let (nets, width, layer) = self.tracks_under_way()?;
        let preview = self.preview_under_way()?;
        let (_, world) = self.routing.world.as_ref()?;
        Some(Wanted {
            world: Arc::downgrade(world),
            asking: Asking { nets, width, layer },
            gone: preview.replaced.clone(),
            pushed: preview.pushed.clone(),
        })
    }

    /// The nets of the tracks that follow the pointer, their width, and the layer that shows as the one worked on.
    fn tracks_under_way(&self) -> Option<(Vec<NetId>, Nm, LayerId)> {
        let layer = self.routing.layer_to_come()?;
        let (nets, width) = match self.routing.now.as_ref()? {
            UnderWay::Track(track) => (vec![track.route.net()], track.route.width()),
            UnderWay::Pair(pair) => (pair.route.nets().to_vec(), pair.route.sizes().0),
            // Only rules of the project that ask about the width need it, and they are kept to by each track.
            UnderWay::Bus(bus) => (bus.route.nets().to_vec(), bus.route.width().unwrap_or_default()),
            _ => return None,
        };
        Some((nets, width, layer))
    }

    /// What the router said of those tracks last.
    pub(super) fn preview_under_way(&self) -> Option<&Preview> {
        match self.routing.now.as_ref()? {
            UnderWay::Track(track) => Some(&track.preview),
            UnderWay::Pair(pair) => Some(&pair.preview),
            UnderWay::Bus(bus) => Some(&bus.preview),
            _ => None,
        }
    }
}
