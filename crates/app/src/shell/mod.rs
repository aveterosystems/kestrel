//! The window round the drawings and panels.
//!
//! - `title_bar`: the top of the window; `view_tabs`: the views in it; `menu_bar`: the menu bar where the system draws none
//! - `toolbar`: the head of the middle panel; `tools`: the tools on it; `middle`: the panel they head, which holds the drawings
//! - `status_bar`: the line at the foot; `strips`: the buttons at the edges that open and close the panels
//! - `gaps`: the gaps between areas, which can be dragged; `carried`: a panel or drawing on its way elsewhere
//! - `window_buttons`: shrinking, growing and closing the window, where the system leaves that to us
//! - `messages`: what the app says near the foot of the window

mod carried;
mod gaps;
mod menu_bar;
pub(crate) mod messages;
mod middle;
mod status_bar;
mod strips;
#[cfg(test)]
mod tests;
mod title_bar;
mod toolbar;
mod tools;
mod view_tabs;
mod window_buttons;
