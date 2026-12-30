#!/usr/bin/env bash
# Builds an example for browsers: scripts/web.sh rotating_cube
# Needs: rustup target add wasm32-unknown-unknown
set -euo pipefail
cd "$(dirname "$0")/.."

example=${1:?usage: scripts/web.sh EXAMPLE [OUTPUT_DIRECTORY]}
out=${2:-out/web/$example}

# The program that writes the JavaScript must match the library exactly.
version=$(sed -n '/^name = "wasm-bindgen"$/{n;s/version = "\(.*\)"/\1/p;}' Cargo.lock)
tools=target/web-tools
if [[ "$("$tools/bin/wasm-bindgen" --version 2>/dev/null)" != "wasm-bindgen $version" ]]; then
    cargo install --locked wasm-bindgen-cli --version "$version" --root "$tools"
fi

target=wasm32-unknown-unknown
# Visitors download this, so size matters most.
export CARGO_PROFILE_RELEASE_OPT_LEVEL=s CARGO_PROFILE_RELEASE_LTO=fat
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_PANIC=abort
cargo build --locked --release --target "$target" -p rust3d-examples --example "$example"
wasm="${CARGO_TARGET_DIR:-target}/$target/release/examples/$example.wasm"
mkdir -p "$out"
"$tools/bin/wasm-bindgen" --target web --no-typescript --out-name app --out-dir "$out" "$wasm"
page=examples/web/$example.html
[[ -f $page ]] || page=examples/web/index.html
cp "$page" "$out/index.html"
echo "Built $out. Browsers refuse to run it from a file, so serve it, for example:"
echo "    python3 -m http.server --directory $out"
