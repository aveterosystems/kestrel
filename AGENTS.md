# Working on this code

Read [docs/PLAN.md](docs/PLAN.md) first. It holds the architecture, the phases and what each must prove.

## Layout

| Crate | Holds | May depend on |
|---|---|---|
| `crates/model` | Board, sheets, geometry. The shape every other crate agrees on. | nothing here |
| `crates/kicad` | Reading and writing KiCad files without losing anything | model |
| `crates/nets` | What joins what in a schematic, and what its texts say | model |
| `crates/step` | Turning the solids in STEP files into coloured triangles | nothing here |
| `crates/render` | Drawing on the GPU with wgpu, 2D and 3D | model, nets, step |
| `crates/sim` | Power, heat and later signals | model |
| `crates/canvas` | Showing wgpu pictures inside a GPUI window. Knows nothing about boards. | GPUI |
| `crates/app` | The window. Only this crate and `canvas` may import GPUI. | all |

Change `crates/model` only when your own work cannot go on without it, keep the change small, and say so in your report: other people build on it at the same time.

## Rules

- The least code that fully does the job. No option, trait or layer for later. Use the standard library, then a dependency already here, then a new well-kept one.
- Lengths are `i64` nanometres. Arcs stay arcs until something has to be drawn or filled.
- The engine never touches the interface, and long work never runs on the interface thread.
- No `unwrap` or `panic` on anything that comes from a file, the GPU or the system. A damaged file gives an error or a repair that is reported, never a crash.
- `unsafe` needs a `SAFETY` comment.
- Comments say why, in one plain sentence. No banners, no history.
- Text the user sees is short and plain, in sentence case, with British spelling.
- The product's name is a placeholder. It appears once, as a constant in `crates/app`.
- Porting from KiCad is allowed (GPLv3 or later). Name the KiCad source file at the top and keep its copyright line. Never copy from Signex or from Altium material.
- Mark a shortcut with a known limit as `// shortcut: <the limit>, <when to upgrade>`.

## Tests

- Anything with a branch, a loop or a formula gets a test that would fail if it were wrong. Prefer checks against an outside truth: `kicad-cli`, an exact answer, a published figure.
- Large files come from `scripts/corpus.sh`, which puts KiCad's demo and test projects in `~/.cache/ecad-corpus` (or `$ECAD_CORPUS`). Tests that need them are `#[ignore]`d, and run with `cargo test --release -- --ignored`. Never copy those files into this repository.
- Before you finish: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Report what you measured and what you did not check. Do not round up.
