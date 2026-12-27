//! How much is left to route, as the panels and the status bar say it.

use gpui::{AnyElement, Context, Div, Hsla, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::{widgets::press, workspace::Workspace};

impl Workspace {
    /// How many connections are left on the whole board. `None` until that is known.
    pub(crate) fn to_route(&self) -> Option<usize> {
        let connections = match self.watched() {
            Some(draft) => &draft.connections,
            None => &self.connections,
        };
        connections.as_ref().map(|c| c.missing)
    }

    /// Red for work left, green for none, and grey until it is known.
    fn routing_colour(&self) -> Hsla {
        match self.to_route() {
            Some(0) => self.theme.ok,
            Some(_) => self.theme.err,
            None => self.theme.ink3,
        }
    }

    fn routing_figure(&self) -> Div {
        let figure = match self.to_route() {
            Some(0) => "None".to_owned(),
            Some(missing) => missing.to_string(),
            None => "–".to_owned(),
        };
        div()
            .relative()
            .flex_none()
            .text_color(self.routing_colour())
            .child(figure)
    }

    /// The figure alone. A click lists the nets.
    pub(super) fn routing_link(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.to_route().is_none_or(|missing| missing == 0) {
            return self.routing_figure().into_any_element();
        }
        press("toroute", "Show unrouted nets", &self.theme)
            .rounded(px(4.))
            .hover(|s| s.underline())
            .child(self.routing_figure())
            .on_click(cx.listener(|this, _, window, cx| this.run("toroute", window, cx)))
            .into_any_element()
    }

    /// A ring in the colour of the figure, and the figure in words.
    pub(crate) fn routing_status(&self) -> (Hsla, String) {
        let words = match self.to_route() {
            Some(0) => "All routed".to_owned(),
            Some(missing) => format!("{missing} to route"),
            None => "– to route".to_owned(),
        };
        (self.routing_colour(), words)
    }
}
