# Instructions for agents working on rust3d

Start with `docs/PROJECT_STATUS.md` (what is done, what is next) and
`git log --oneline`. Architecture is in `docs/ARCHITECTURE.md`, the reasons in
`docs/decisions/`.

## Commands

```console
scripts/ci.sh                                                   # everything CI checks
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
RUST3D_ADAPTER=software cargo test --workspace --all-features   # on the CPU
scripts/vrooom.sh cargo test --workspace --all-features         # on VROOOM
```

Testing one crate without `--all-features` (`-p rust3d-core`) skips the JSON code.
`CARGO_TARGET_DIR` may be set in the environment; do not assume `target/`.

## Rules

- A rendering change is not done until you have rendered something and looked at the
  picture: `cargo run -p rust3d-cli -- render examples/scenes/table.json -o out/t.png`.
- If approved pictures in `examples/expected` change, look at `out/gallery/index.html`
  before using `gallery --update`, and tell the user what changed.
- Compute expected pixel values by hand in tests. Do not paste in what the renderer
  happened to produce.
- `rust3d-core` must not depend on wgpu, winit or anything else that draws.
- Uniform layouts exist twice: `shader.wgsl` and `FrameData`/`push_object` in
  `renderer.rs`. Change both. The same goes for `overlay.wgsl` and `Instance` in
  `overlay.rs`.
- A new core feature is not finished until `scene_file.rs`, `report.rs` and
  `docs/scene-format.md` know about it.
- wgpu changes its API every few months. Read the source of the version in
  `Cargo.lock` rather than relying on memory.
- Update `docs/PROJECT_STATUS.md` with every milestone.
- Do not publish, push, or post upstream unless the user asks.
