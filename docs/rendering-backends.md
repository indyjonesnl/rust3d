# Rendering backends

rust3d draws with wgpu on Vulkan, Metal or Direct3D 12. Only Vulkan on Linux has been
tested. OpenGL is deliberately not enabled ([ADR 3](decisions/0003-software-rendering-through-vulkan-drivers.md)).

## Choosing a driver

In order of precedence:

1. `Renderer::builder(w, h).adapter(..)` with `Software` or `Named(..)`, or the CLI's
   `--adapter`.
2. The `RUST3D_ADAPTER` environment variable: `software`, or part of a name such as
   `nvidia` or `llvmpipe`.
3. The fastest one available. That is a software driver if there is no GPU.

`rust3d adapters` lists what there is. The Vulkan loader's own `VK_DRIVER_FILES` also
works and limits what all of the above can see.

## Without a GPU

A software Vulkan driver makes the CPU look like a GPU, so no rendering code is
specific to it.

```dockerfile
FROM ubuntu:24.04
RUN apt-get update && apt-get install -y --no-install-recommends libvulkan1 mesa-vulkan-drivers
```

This was tested in a container without `/dev/dri`: the example scene came out identical,
to the byte, to the one rendered on the host with the same version of lavapipe.

| Driver | Maturity | Advice |
| --- | --- | --- |
| **lavapipe** (Mesa) | Years old, Vulkan conformant, packaged by Linux distributions | Use this |
| **VROOOM** (Google) | First public in December 2026, changes daily, not yet certified, no releases | Promising; test with it |
| **SwiftShader** (Google) | Mature | Not tested |

### Measurements

100 spheres of 3,968 triangles with three lights, 1280x720, 4x multisampling, including
copying the picture back. Laptop with a Core i7-14650HX, release build.
The machine was busy with other work, so read these as rough proportions.

| Driver | Start-up | Typical frame |
| --- | --- | --- |
| lavapipe (LLVM 20) | 50 ms | 65-70 ms |
| VROOOM (`cf2c4ab`) | 300-350 ms | 78-83 ms |
| Intel integrated GPU | 105 ms | 11 ms |
| NVIDIA RTX 5070 Laptop | 240 ms | 1.8 ms |

### Do drivers agree?

Nearly. In the 1280x720 examples, between 1 and 64 of 921,600 pixels differ by more than
8/255 between lavapipe and each of the others. One driver repeats itself exactly. So compare
images from different drivers with a tolerance, and from the same driver without.

## VROOOM

```console
scripts/vrooom.sh cargo test --workspace --all-features
```

downloads, builds and selects a pinned version. All rust3d tests pass on it.

**Integration path.** VROOOM is a standard Vulkan driver (an "ICD"), so the Vulkan loader finds
it through `VK_DRIVER_FILES` and wgpu needs no changes. There is one catch: a driver must
report which conformance suite it passed, VROOOM honestly reports none, and wgpu then *hides* it
unless the program sets `InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER`. rust3d looks for
a conformant driver first and, if none matches, tries again with that flag and logs a warning.

### Other programs on VROOOM

Any program that uses wgpu can run on it, if it builds its `InstanceDescriptor` with `with_env()` and
`WGPU_ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER=1` is set, as `scripts/vrooom.sh` does.
