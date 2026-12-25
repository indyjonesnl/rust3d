#!/usr/bin/env bash
# Runs a command with VROOOM, Google's software Vulkan driver, as the only
# Vulkan driver. Works for any program that uses Vulkan, not just rust3d.
#
#   scripts/vrooom.sh cargo test --workspace --all-features
#
# The first run downloads and builds VROOOM into target/vrooom, which takes a
# few minutes and needs: clang, wayland-scanner, wayland-protocols,
# libwayland-dev, libxcb1-dev and libxcb-shm0-dev.
set -euo pipefail

# Pinned, because VROOOM changes daily. This is the commit that was tested.
commit=cf2c4ab
repository=https://github.com/google/vrooom.git

if [[ $# -eq 0 ]]; then
    echo "usage: $0 command [argument...]" >&2
    exit 2
fi

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
directory=$root/target/vrooom
manifest=$directory/$commit.json

if [[ ! -e $manifest ]]; then
    source=$directory/source
    if [[ ! -d $source/.git ]]; then
        git clone --quiet "$repository" "$source" >&2
    fi
    git -C "$source" fetch --quiet origin >&2
    git -C "$source" checkout --quiet "$commit" >&2
    cargo build --release --manifest-path "$source/Cargo.toml" -p vrooom-icd \
        --target-dir "$directory/build" >&2
    library=$directory/build/release/libvulkan_vrooom.so
    [[ -e $library ]]
    sed -e "s|@LIBRARY_PATH@|$library|" -e "s|@API_VERSION@|1.4.369|" \
        "$source/vrooom_icd.json.in" >"$manifest"
fi

# wgpu hides drivers that have not passed Vulkan conformance. rust3d falls back
# to them by itself; this variable asks other programs that honour it.
export WGPU_ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER=1
# VK_ICD_FILENAMES is the older name of VK_DRIVER_FILES.
export VK_DRIVER_FILES=$manifest VK_ICD_FILENAMES=$manifest
exec "$@"
