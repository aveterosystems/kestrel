# Vendored GPUI crates

Six crates of [GPUI](https://github.com/zed-industries/gpui) 0.3.0 from crates.io, under the Apache licence in each
folder. The root `Cargo.toml` puts them in the place of the published ones, for us and for gpui-component. The other
GPUI crates come from crates.io as usual.

| Crate | Why it is here |
|---|---|
| `gpui` | `Window::gpu_device`, `Window::paint_external_texture` and `ExternalTexture`; `App::on_app_should_quit` |
| `gpui_platform_apple` | Metal looks up external textures and waits for them |
| `gpui_renderer_d3d11` | The same for Direct3D 11, and on a machine without a GPU the software renderer wgpu also picks |
| `gpui_renderer_wgpu` | The same for wgpu, and a device with the adapter's full limits |
| `gpui_platform_macos` | Asks the app when the system wants it to quit (`applicationShouldTerminate:`) |
| `gpui_platform_windows` | The same at the end of a session (`WM_QUERYENDSESSION`) |

GPUI 0.3.0 cannot show a texture an application drew on the GPU
([issue 14](https://github.com/zed-industries/gpui/issues/14)). With the change it paints one the way it paints an image
from its atlas, so order, clipping, round corners and opacity need no new code and no shader changes.

Nor can an application say "not yet" when it is told to quit from the Dock, or because the user logs off or shuts
down. With the second change it is asked first, and can ask about unsaved changes. It is not asked when it quits by
itself with `App::quit`. Linux has no such question in GPUI's backend, so nothing is asked there.

[gpui-texture.patch](gpui-texture.patch) and [gpui-should-quit.patch](gpui-should-quit.patch) are the whole changes,
against the published sources. They do not depend on each other. Examples, benchmarks, integration tests and
`Cargo.lock` were left out, along with their entries in `Cargo.toml`; nothing else differs.

## Moving to a new release

1. Replace the six folders with the published crates, left out as above.
2. Run `git apply vendor/gpui-texture.patch vendor/gpui-should-quit.patch` from the root, and mend what does not apply.
3. Run `cargo test -p ecad-canvas -p ecad-app` on all three systems.
4. Commit after each patch, and write it again from its commit:
   `git show --format= <commit> -- vendor/gpui* ':!*.patch' > vendor/<name>.patch`.
