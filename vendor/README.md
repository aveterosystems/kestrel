# Vendored GPUI crates

Four crates of [GPUI](https://github.com/zed-industries/gpui) 0.3.0 from crates.io, under the Apache licence in each
folder. The root `Cargo.toml` puts them in the place of the published ones, for us and for gpui-component. The other
GPUI crates come from crates.io as usual.

| Crate | Why it is here |
|---|---|
| `gpui` | `Window::gpu_device`, `Window::paint_external_texture` and `ExternalTexture` |
| `gpui_platform_apple` | Metal looks up external textures and waits for them |
| `gpui_renderer_d3d11` | The same for Direct3D 11, and on a machine without a GPU the software renderer wgpu also picks |
| `gpui_renderer_wgpu` | The same for wgpu, and a device with the adapter's full limits |

GPUI 0.3.0 cannot show a texture an application drew on the GPU
([issue 14](https://github.com/zed-industries/gpui/issues/14)). With the change it paints one the way it paints an image
from its atlas, so order, clipping, round corners and opacity need no new code and no shader changes.

[gpui-texture.patch](gpui-texture.patch) is the whole change, against the published sources. Examples, benchmarks,
integration tests and `Cargo.lock` were left out, along with their entries in `Cargo.toml`; nothing else differs.

## Moving to a new release

1. Replace the four folders with the published crates, left out as above.
2. Run `git apply vendor/gpui-texture.patch` from the root, and mend what does not apply.
3. Run `cargo test -p ecad-canvas` on all three systems.
4. Write the patch again: `git diff <commit with the untouched crates> -- vendor/gpui* ':!*.patch' > vendor/gpui-texture.patch`.
