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
- **Command** (`rust3d-cli/tests/cli.rs`): runs the program. Includes a golden image, and a check that the
  report and the renderer agree about where things are on screen.

### The golden image

`crates/rust3d-cli/tests/golden/table.png` was made with lavapipe. The test tolerates 0.2% of pixels differing
by more than 8/255; four drivers pass. To accept an intended change:

```console
UPDATE_GOLDEN=1 RUST3D_ADAPTER=software cargo test -p rust3d-cli
```

then open the file and look at it.

## Conventions

- Lints are configured in `Cargo.toml`. `unsafe` is forbidden; `unwrap` is for tests.
- Public items are documented. Error messages are lower case and suggest what to do.
- Decision records are numbered and not rewritten: a new record replaces an old one.

## Continuous integration

`.github/workflows/ci.yml` runs the same commands on lavapipe. It has never run, because the project is not
hosted yet.
