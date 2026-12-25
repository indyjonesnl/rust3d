# Contributing

Bug reports, fixes and proposals are welcome. For anything larger than a fix,
open an issue first: "not yet" is a common answer while the core settles.

## Principles

1. Simple beats flexible. No abstraction without two real users of it.
2. No feature is documented before it exists.
3. Errors say what is wrong and what would be right.
4. Everything must work without a GPU, a window and a display server.

## Before sending a change

```console
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

- Rendering changes need a pixel test in `crates/rust3d-render/tests/render.rs`,
  preferably against a value worked out by hand.
- If a picture is meant to change, regenerate the golden image, *look at it*,
  and say so. See [docs/development](docs/development/README.md).
- Decisions that will be hard to reverse need a record in `docs/decisions/`.
- `unsafe` is forbidden in this workspace.

Contributions are licensed under MIT or Apache 2.0, at the user's option.
