//! The project that comes with the program, for someone who has not opened one yet. Its picture gives way to that of
//! its heat where the pointer is. `crates/app/example` says where it is from.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
};

use ecad_parts::unzip;
use gpui::{
    AnyElement, AppContext, Context, Div, FontWeight, Image, ImageFormat, ImageSource, IntoElement, MouseMoveEvent,
    ObjectFit, ParentElement, Styled, StyledImage, Window, div, img, prelude::*, px, relative,
};

use crate::{
    settings,
    start::view::Sizes,
    widgets::{
        button,
        rows::{pairs, row},
    },
    workspace::Workspace,
};

const PROJECT: &[u8] = include_bytes!("../../example/royalblue54l-feather.zip");
static PLAIN: LazyLock<Arc<Image>> = LazyLock::new(|| picture(include_bytes!("../../example/plain.png")));
static HEAT: LazyLock<Arc<Image>> = LazyLock::new(|| picture(include_bytes!("../../example/heat.png")));

/// Its folder, and the file that opens it.
const FOLDER: &str = "RoyalBlue54L-Feather";
const FILE: &str = "RoyalBlue54L-Feather.kicad_pro";

/// How big its board is, in nanometres.
const SIZE: [f64; 2] = [58.42e6, 22.86e6];

/// How much of the picture shows no heat, until the pointer says otherwise. The rest covers the part that is warm.
pub(super) const SPLIT: f32 = 0.52;

fn picture(bytes: &[u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))
}

impl Workspace {
    /// `left` is where the page begins in the window.
    pub(super) fn example_view(&self, sizes: Sizes, left: f32, cx: &mut Context<Self>) -> Div {
        let [wide, high] = sizes.hero;
        let left = left + (sizes.page - wide - sizes.between - sizes.figures) / 2.;
        let split = self.start.split.unwrap_or(SPLIT);
        let whole = |picture: &Arc<Image>| {
            let picture = img(ImageSource::Image(picture.clone()));
            picture.w(px(wide)).h(px(high)).object_fit(ObjectFit::Contain)
        };
        let warm = div()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .left(relative(split))
            .overflow_hidden()
            // On the ground of the page, or the plain board would shine through at its edges.
            .bg(self.theme.ground)
            .child(whole(&HEAT).absolute().right_0().top_0());
        let board = div()
            .id("example board")
            .debug_selector(|| "example board".into())
            .relative()
            .flex_none()
            .w(px(wide))
            .h(px(high))
            .cursor(gpui::CursorStyle::ResizeLeftRight)
            .child(whole(&PLAIN))
            .child(warm)
            .child(self.split_line(split))
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                let share = (f32::from(e.position.x) - left) / wide;
                this.start.split = Some(share.clamp(0.02, 0.98));
                cx.notify();
            }));
        div()
            .mt(px(40.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(sizes.between))
            .child(board)
            .child(self.example_figures(sizes.figures, cx))
    }

    /// Where the plain board ends and the warm one begins.
    fn split_line(&self, at: f32) -> Div {
        let handle = div()
            .absolute()
            .left(px(-4.))
            .top(relative(0.5))
            .mt(px(-13.))
            .w(px(9.))
            .h(px(26.))
            .rounded(px(5.))
            .bg(self.theme.ink);
        div()
            .absolute()
            .left(relative(at))
            .top(relative(0.08))
            .bottom(relative(0.08))
            .w(px(1.))
            .bg(self.theme.ink2)
            .child(handle)
    }

    fn example_figures(&self, wide: f32, cx: &mut Context<Self>) -> Div {
        let (theme, unit) = (&self.theme, self.unit());
        let [long, short] = SIZE;
        let rows = vec![
            row("Size", format!("{} × {}", unit.show(long, 1), unit.full(short, 1))),
            row("Layers", "8"),
            row("Power", "0.5 W in U1, assumed"),
            row("Heat", "44\u{a0}°C near U1"),
        ];
        div()
            .flex_none()
            .w(px(wide))
            .child(
                div()
                    .text_size(px(17.))
                    .line_height(px(24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("RoyalBlue54L Feather"),
            )
            .child(div().text_color(theme.ink3).child("Example project, by Lord's Boards"))
            .child(div().mt(px(14.)).mb(px(16.)).child(pairs(theme, rows)))
            .child(self.example_button(cx))
    }

    fn example_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let open = button("openExample", "Open the example", &self.theme).debug_selector(|| "open example".into());
        let open = open.on_click(cx.listener(|this, _, window, cx| this.open_example(window, cx)));
        div().flex().child(open).into_any_element()
    }

    /// Opens a copy of it, which is the user's to change. One that is there already is opened as it was left.
    fn open_example(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = settings::examples() else {
            return self.flash("Couldn't find a folder to put the example in.", cx);
        };
        let unpacked = cx.background_spawn(async move { unpacked_in(&folder) });
        cx.spawn_in(window, async move |this, cx| {
            let unpacked = unpacked.await;
            let _ = this.update_in(cx, |this, window, cx| match unpacked {
                Ok(file) => this.open_at(file, None, window, cx),
                Err(why) => this.flash(format!("Couldn't unpack the example. {why}"), cx),
            });
        })
        .detach();
    }
}

/// The example's project file in a folder of examples, where it is put first if it is not there.
pub(super) fn unpacked_in(folder: &Path) -> Result<PathBuf, String> {
    let to = folder.join(FOLDER);
    if !to.join(FILE).exists() {
        // Under another name until all of it is there, so that nobody opens half of it.
        let part = folder.join(format!("{FOLDER}.part"));
        let write = |name: &str, bytes: &[u8]| -> io::Result<()> {
            let file = part.join(name);
            fs::create_dir_all(file.parent().unwrap_or(&part))?;
            fs::write(file, bytes)
        };
        for (name, bytes) in unzip(PROJECT.to_vec())? {
            write(&name, &bytes).map_err(|why| format!("{why}."))?;
        }
        fs::rename(&part, &to).map_err(|why| format!("{why}."))?;
    }
    Ok(to.join(FILE))
}
