# 29. swash for text

2026-12-31. Accepted.

## Context

Overlays need letters: measured, kerned, broken into lines, and drawn from 12 to 200 pixels. The library must be pure Rust, for WebAssembly
and Android, and `unsafe` stays forbidden in rust3d itself.

## Alternatives

- **fontdue.** Small and fast. It kerns with the old `kern` table only, while most new fonts have their kerning in `GPOS`. It does not shape text.
- **ab_glyph.** Small and well tried, with the same limits: outlines and simple kerning, no shaping, no line breaking.
- **cosmic-text or parley.** They do everything, including editing, fallback between fonts and right-to-left text, with many more
  dependencies and their own idea of layout.

## Decision

swash. It reads `GPOS` and `kern`, forms ligatures, knows Unicode's rules for breaking lines, supports variable fonts and
collections, and draws outlines with exact coverage. Layout itself is ours, in `text.rs`: wrapping, aligning and ellipses are little code.

- Letters are drawn once for each size, and stored. Below 40 pixels there are four versions, a quarter of a pixel apart, so that spacing stays even.
  Baselines are on whole pixels.
- No hinting. Screens that menus are for have enough pixels.
- The box of a run of text goes from the font's ascent to its descent, whatever the letters. `ink` is the box of the letters.

## Consequences

- No right-to-left scripts, coloured emoji, or fallback to other fonts. If the first is needed, parley is the way.
- swash 0.2.11 panics on some damaged fonts, so `Font::new` checks the tables it relies on. 5,000 randomly damaged fonts caused no panic.
- Its context remembers the axes of the last variable font it scaled, and draws the next font with them. We always set them; a
  test keeps it so. Look at this again when updating.
