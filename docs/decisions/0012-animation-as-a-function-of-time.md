# 12. Animation is data in the scene and a function of time

2026-12-26. Accepted.

## Context

glTF files contain animations, scene files should be able to describe motion, and agents and tests need to see a moving
scene at a chosen moment. three.js has an `AnimationMixer` per model, with actions that are played, stopped and faded, and
that is advanced by the time since the last frame.

## Alternatives

- **A mixer as in three.js.** What it shows depends on every call before, so a picture of the third second takes playing three
  seconds. It must be kept alongside the scene, and copying a model means making another.
- **Only a function `animation.apply(&mut scene, time)`.** Simple, but every program would have to keep the animations of every
  model, and translate their object ids when a model is copied into a scene.

## Decision

- `Scene::animations` is a public list. `add_scene` copies animations and makes them move the copies.
- `Scene::animate(time)` sets the transforms for a time. It keeps no state.
- What a mixer keeps as state is plain data in `Animation`: `weight`, `start` and `repeat`. Animations that move the same object
  are averaged by weight; a program fades by changing weights. `Scene::play` switches.
- Of the animations in a glTF file, those play that move nothing an earlier one moves. Files with one animation per object then work
  as intended, and so do characters with a walk and a run.
- Euler angles in degrees are a kind of curve of their own. As quaternions, 0 and 360 degrees are the same and nothing would turn.
- `smooth` curves are monotone between keys (Fritsch and Butland), so an object that should stand on the floor does not dip into it.

## Consequences

- `--time` for any command is one line, and pictures of motion can be compared like any other.
- Programs that change an animated property themselves are overruled at the next `animate`. They can animate a parent instead.
- When all animations of an object stop, it stays where it was rather than return to its original place, which is not remembered.
- There is no playback speed. It would make the present depend on past speeds; a program can pass a scaled time instead.
- Only transforms can be animated. Skins need nothing more; morph targets, colours and lights would need new kinds of channels.
