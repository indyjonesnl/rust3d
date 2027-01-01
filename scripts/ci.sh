#!/usr/bin/env bash
# Everything continuous integration checks, so that it can be run anywhere.
# Leaves a page with all example scenes in out/gallery/index.html.
set -euo pipefail
cd "$(dirname "$0")/.."

# The approved pictures were drawn on the CPU, so compare like with like.
export RUST3D_ADAPTER=${RUST3D_ADAPTER:-software}

step() { printf '\n== %s\n' "$*"; "$@"; }

step cargo fmt --all -- --check
step cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
# What is optional must really be.
step cargo clippy --locked -p rust3d -p rust3d-render --all-targets -- -D warnings

# Before the tests, so that there are pictures to look at if they fail.
gallery=0
# GPUs round differently, which shows along the many edges of relief.
[[ $RUST3D_ADAPTER == software ]] && differ=0.002 || differ=0.006
step cargo run --locked -p rust3d-cli -- gallery examples/scenes \
    --expected examples/expected --output out/gallery --max-fraction "$differ" || gallery=$?

step cargo test --workspace --all-features --locked

# A window needs a display; servers can pretend to have one.
if command -v xvfb-run >/dev/null; then
    step env -u WAYLAND_DISPLAY xvfb-run -a cargo run --locked -p rust3d-cli -- \
        view examples/scenes/castle.json --frames 5
else
    printf '\n== skipped: opening a window (xvfb-run is not installed)\n'
fi

# Browsers. Running there needs a browser with WebGPU, so this only compiles.
if rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown; then
    step cargo clippy --locked --target wasm32-unknown-unknown -p rust3d -p rust3d-examples --all-features \
        --lib --example rotating_cube --example scenes -- -D warnings
else
    printf '\n== skipped: compiling for browsers (rustup target add wasm32-unknown-unknown)\n'
fi

# Android. Programs for it have their own loop, so without winit.
if rustup target list --installed 2>/dev/null | grep -qx aarch64-linux-android; then
    step cargo clippy --locked --target aarch64-linux-android -p rust3d --features json,gltf,overlay -- -D warnings
else
    printf '\n== skipped: compiling for Android (rustup target add aarch64-linux-android)\n'
fi

RUSTDOCFLAGS="-D warnings" step cargo doc --workspace --all-features --no-deps --locked

if [[ $gallery -ne 0 ]]; then
    echo "error: scenes do not look as approved; see out/gallery/index.html" >&2
    exit "$gallery"
fi
printf '\nAll checks passed. Pictures: out/gallery/index.html\n'
