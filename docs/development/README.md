# Development

## Setup

Rust 1.98 or newer and a Vulkan driver; on Debian and Ubuntu `mesa-vulkan-drivers` is enough. The
workspace has been checked with 1.98 and 1.100.

## Everyday commands

```console
cargo fmt --all
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

Tests that draw use the default driver. To try another, set `RUST3D_ADAPTER` (for example `software`), or
prefix the command with `scripts/vrooom.sh`. They fail if there is no driver at all; that is intended,
since silently skipped tests prove nothing.

## Kinds of tests

- **Core** (`rust3d-core`): mathematics and data. Solids are checked against their analytic volume, which also
  proves that they are closed and wound outwards.
- **Pixels** (`rust3d-render/tests/render.rs`): small scenes whose pixels are compared to values derived by hand.
- **Overlays** (`rust3d-render/tests/overlay.rs`): the same for flat shapes, images and text. `boxes.ttf`, written by
  `scripts/make-font.py`, has letters that are rectangles, so that their pixels can be worked out by hand.
- **WebGL** (`rust3d-render/tests/shaders.rs`): the overlay's shader translates to WebGL 2's language.
- **Files** (`rust3d-assets/tests/gltf.rs`): small models written by hand, and damaged ones, which must not cause panics.
- **Command** (`rust3d-cli/tests/cli.rs`): runs the program. Includes the approved pictures below, and a check that the
  report and the renderer agree about where things are on screen.

### Approved pictures

Each scene in `examples/scenes` has an approved picture in `examples/expected`, drawn with lavapipe. Tests tolerate
0.2% of pixels differing by more than 8/255; lavapipe, VROOOM, NVIDIA and Intel all pass. Most differences are in
wireframes, because drivers may choose different pixels for lines, and along the edges of relief. The latter is why tests
tolerate 0.6% unless `RUST3D_ADAPTER` is `software`: an Apple M1 Pro differs in 0.3% of `streetlamp`.

If a picture changes, look at `out/gallery/index.html`, which shows both pictures and marks the differences. To accept:

```console
cargo run -p rust3d-cli -- gallery examples/scenes -o out/gallery \
    --expected examples/expected --adapter software --update
```

Do not approve pictures from a GPU, or CI fails. What lavapipe draws also depends on the processor: without AVX, so on ARM and in
emulated containers, 0.6% of `streetlamp` differs from GitHub's runners. The other scenes come out the same. Without an x86 computer,
take the picture from the `gallery` artifact of the failed run, after looking at it.

To add a scene, put it in `examples/scenes` and do the same. The models are written by
`scripts/make-rocket.py` and `scripts/make-walker.py`.

## Conventions

- Lints are configured in `Cargo.toml`. `unsafe` is forbidden; `unwrap` is for tests.
- Public items are documented. Error messages are lower case and suggest what to do.
- Decision records are numbered and not rewritten: a new record replaces an old one.

## Continuous integration

`scripts/ci.sh` runs every check, on the CPU. If `xvfb-run` is installed it also opens a window on a virtual
display; otherwise it says that it skipped that. `.github/workflows/ci.yml` only installs a driver and a virtual display, calls that script and
keeps the gallery as a downloadable artifact, also when a check fails.

The script has been run in a clean Ubuntu 24.04 container without a GPU, where it takes about a minute and a half
on 24 threads. On GitHub's runners the
workflow takes about three minutes, and all pictures match exactly.
