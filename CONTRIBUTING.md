# Contributing

## Setup

You need stable Rust (pinned in `rust-toolchain.toml`), Node.js 22.19+ and pnpm. The root `package.json` pins the pnpm version; Corepack or pnpm itself switches to it.

```sh
pnpm install
cargo test --locked --lib --test library --test renderer --test conformance
pnpm prompt:test
```

| Path | Workspace | Purpose |
| --- | --- | --- |
| `.` | Cargo | The `openui-rune` crate. The only released package. |
| `playground/` | Cargo | WebAssembly build of the crate for the docs playground. |
| `starter/` | standalone | An app that depends on the crate through Git, as users do. |
| `docs/` | pnpm | Blume documentation site and playground UI. |
| `prompt/` | pnpm | Generates a system prompt from the exported LibrarySpec. |

## Docs and playground

The playground build needs the WebAssembly target and the `wasm-bindgen` CLI that matches `Cargo.lock`:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
pnpm docs:dev
```

`pnpm docs:build` writes the static site to `docs/dist/`. Deploy only that folder.

## Changesets

If your change affects crate users, add a changeset and commit it with your pull request:

```sh
pnpm changeset
```

Choose `cargo/openui-rune` and a bump: `patch` for fixes, `minor` for features. Until 1.0, breaking changes are `minor` too. Write the summary for people using the crate. Docs-only and tooling changes don't need one.

## Releasing

1. On an up-to-date `main`, run `pnpm release`. Sampo consumes the changesets, bumps `Cargo.toml` and `Cargo.lock`, and prepends `CHANGELOG.md`. The script then moves the Git tag in the starter, README and install docs to the new version.
2. Open a pull request with the result. CI checks that every install reference matches the crate version.
3. After merging, the Release workflow waits for CI, then runs `sampo publish`. Sampo creates the `vX.Y.Z` tag and the GitHub release. Nothing is published to crates.io or npm.
