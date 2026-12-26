# Security

rust3d is at version 0.1; only the latest commit is supported.

Do not report vulnerabilities in public issues. On GitHub, open the *Security* tab and
choose *Report a vulnerability*; only the maintainers can read it.

## What to expect

- The workspace forbids `unsafe`. Memory safety therefore rests on dependencies,
  chiefly wgpu, and on the graphics driver.
- Scene files are validated, and tessellation is capped, but total size is not
  limited: many objects or a deep hierarchy can exhaust memory or time. Run
  untrusted scenes under resource limits.
- Software Vulkan drivers run in the calling process. VROOOM in particular describes
  its default build as meant for trusted workloads.
