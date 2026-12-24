//! GPUI without a screen.

use std::sync::Arc;

use gpui::HeadlessAppContext;
#[cfg(target_os = "windows")]
use gpui::Size;

/// GPUI has headless renderers for macOS and Linux only. On Windows this draws for a window that is never shown.
#[cfg(target_os = "windows")]
struct Hidden(gpui_renderer_d3d11::D3D11Renderer);

#[cfg(target_os = "windows")]
impl Hidden {
    fn new(session: &gpui_renderer_d3d11::D3D11Session) -> anyhow::Result<Self> {
        use windows::{Win32::UI::WindowsAndMessaging::*, core::w};
        let (style, extended) = (WS_POPUP, WINDOW_EX_STYLE::default());
        // SAFETY: a plain call, with a window class every process has.
        let window =
            unsafe { CreateWindowExW(extended, w!("STATIC"), None, style, 0, 0, 1, 1, None, None, None, None) }?;
        let font = gpui_renderer_d3d11::FontRenderingParams {
            gamma_ratios: [0.; 4],
            grayscale_enhanced_contrast: 0.,
            subpixel_enhanced_contrast: 0.,
            is_bgr: false,
        };
        Ok(Self(session.create_renderer(window, font)?))
    }
}

#[cfg(target_os = "windows")]
impl gpui::PlatformHeadlessRenderer for Hidden {
    fn render_scene_to_image(
        &mut self,
        scene: &gpui::Scene,
        size: Size<gpui::DevicePixels>,
    ) -> anyhow::Result<image::RgbaImage> {
        self.0.resize(size);
        self.0.render_to_image(scene, gpui::WindowBackgroundAppearance::Opaque)
    }

    fn render_scene(&mut self, scene: &gpui::Scene, size: Size<gpui::DevicePixels>) -> anyhow::Result<()> {
        self.0.resize(size);
        self.0.draw(scene, gpui::WindowBackgroundAppearance::Opaque)
    }

    fn sprite_atlas(&self) -> Arc<dyn gpui::PlatformAtlas> {
        self.0.sprite_atlas()
    }
}

/// An app that draws, but never on a screen.
pub fn context() -> HeadlessAppContext {
    #[cfg(target_os = "windows")]
    let renderer = {
        let session = gpui_renderer_d3d11::D3D11Session::new(true).unwrap();
        move || {
            Ok(Some(
                Box::new(Hidden::new(&session)?) as Box<dyn gpui::PlatformHeadlessRenderer>
            ))
        }
    };
    #[cfg(not(target_os = "windows"))]
    let renderer = gpui_platform::current_headless_renderer;
    HeadlessAppContext::with_platform(Arc::new(gpui::NoopTextSystem::new()), Arc::new(()), renderer)
}
