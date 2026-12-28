//! Things in a row that glide to their new places when one before them comes, goes or changes size.

use gpui::{
    AnyElement, App, Axis, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    Pixels, Window, point, px,
};

use crate::widgets::motion::{EASE, eased};

/// A child that glides along one direction whenever its place in the row changes.
pub(crate) struct Settling {
    id: ElementId,
    along: Axis,
    child: AnyElement,
}

pub(crate) fn settling(id: impl Into<ElementId>, along: Axis, child: impl IntoElement) -> Settling {
    Settling {
        id: id.into(),
        along,
        child: child.into_any_element(),
    }
}

impl Element for Settling {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        // Without how far the row is scrolled, which is to follow the wheel at once.
        let at = bounds.origin - window.element_offset();
        let place = f32::from(match self.along {
            Axis::Horizontal => at.x,
            Axis::Vertical => at.y,
        });
        let behind = px(eased("place", place, 260, EASE, window, cx) - place);
        let by = match self.along {
            Axis::Horizontal => point(behind, px(0.)),
            Axis::Vertical => point(px(0.), behind),
        };
        window.with_element_offset(by, |window| self.child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}
