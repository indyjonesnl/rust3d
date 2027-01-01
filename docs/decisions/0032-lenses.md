# 32. What is out of focus is blurred quickly for live scenes, and exactly for photos

2027-01-01. Accepted.

## Context

Cameras focus at one distance, and pictures without any blur look made by a computer. `still_life` averaged 160 pictures in its own code for that,
which is right but far too slow for a window.

## Alternatives

- **Only the average.** Simple and right, but not live.
- **Only a blur of the finished picture.** Fast, but it cannot know what is behind the edge of something near, and large blurs show grain.
- **A blur that looks at a fixed circle around each pixel** (Gustafsson, 2018). One pass, but it looks far even where nothing blurs.
- **The blur at half size.** About four times as fast, but thin things in focus need care, and it is fast enough without.

## Decision

- `Scene::lens` has the distance of the focus and the width of the opening in the units of the scene. That follows from what a scene shows, so it
  is content. F-numbers would need the size of a sensor, which scenes do not have.
- `Quality::lens_samples` says how well `render` does it: 0 in `FAST`, 32 in `STANDARD`, 64 in `HIGH`. Scenes without a lens pay nothing.
- `lens.rs` and `lens.wgsl` blur the finished picture, before bloom, vignette and grain. The radius follows from depth, which is drawn first as for
  occlusion ([ADR 20](0020-occlusion.md)). Each pixel averages what is as far away or farther over its own radius, and then adds what is nearer and
  reaches it, as much as that covers.
- Squares as wide as the largest blur tell how far to look. Each of 4 x 4 pixels looks elsewhere, and an average over those hides it.
- `Renderer::render_photo` averages as many pictures as you like, in 32-bit numbers on the GPU. Each has its own point of the lens, of the pixel, and
  directions for soft shadows and occlusion. Shadow maps are drawn once.
- Both average colours after tone mapping, as eyes see them, but light beyond white counts as much as it is brighter, up to 32 times. Otherwise lamps would
  turn grey when they blur.

## Consequences

- The width of a blurred edge matches geometry in both, which tests check at two distances. `still_life` lost its own code; 0.06% of its pixels
  differ by more than 8/255.
- Measured on an Apple M1 Pro, in ms per frame without and with a lens:

  | | `FAST` | `STANDARD` | `HIGH` |
  | --- | --- | --- | --- |
  | lens, 1920 x 1080 | 2.0, 2.0 | 2.9, 7.0 | 12.5, 18.7 |
  | table, 1920 x 1080 | 0.6, 0.6 | 0.7, 3.8 | 5.2, 8.6 |
  | table, 3840 x 2160 | 2.1, 2.2 | 2.2, 16.2 | 18.4, 37.4 |

- The quick blur goes up to 5% of the picture's height, and has faint grain around very bright things.
- It goes by the depth of solid things. Transparent ones blur as much as what is behind them.
- It is left out with several views and in live pictures. `Renderer::frame_quality` tells of the former.
- Photos have no overlay, and show one moment: nothing blurs because it moves.
