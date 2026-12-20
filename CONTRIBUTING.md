# Contributing

## Setup

You need stable Rust (pinned in `rust-toolchain.toml`), Node.js 22.19+ and pnpm. The root `package.json` pins the pnpm version; Corepack or pnpm itself switches to it.

```sh
pnpm install
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --lib --tests
cargo test --locked --no-default-features
cargo test --locked --doc
pnpm prompt:test
```

For local performance comparisons run `cargo test --locked --release --test performance -- --ignored --nocapture --test-threads=1`. These medians exclude layout and painting. Table timings measure redraws after the first build.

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

`pnpm docs:build` writes the static site to `docs/dist/`. Deploy only that folder (`vercel deploy --cwd docs/dist --prod`). The root `vercel.json` turns off Vercel's Git deployments: their builders have no Rust or WebAssembly toolchain, so a Git build would publish an empty site.

## Changesets

If your change affects crate users, add a changeset and commit it with your pull request:

```sh
pnpm changeset
```

Choose `cargo/openui-rune` and a bump: `patch` for fixes, `minor` for features. Until 1.0, breaking changes are `minor` too. Write the summary for people using the crate. Docs-only and tooling changes don't need one.

## Releasing

Releases are automated by the Release workflow, which runs after CI passes on `main`:

1. While changesets are pending, [Sampo](https://github.com/bruits/sampo) opens or updates a **Release (main)** pull request from `release/main`. It consumes the changesets, bumps `Cargo.toml` and `Cargo.lock`, and prepends `CHANGELOG.md`. The workflow then moves the Git tag in the starter, README and install docs to the new version and runs CI on the PR.
2. Review the changelog and merge the PR when you want to ship. More merged changesets keep updating the same PR.
3. After the merge, Sampo creates the `vX.Y.Z` tag and the GitHub release. While `Cargo.toml` says `publish = false`, nothing goes to crates.io.

To preview locally, run `pnpm exec sampo release --dry-run`.

## Publishing to crates.io

crates.io rejects crates with Git dependencies, so the crate ships through Git tags until Rune publishes its `rune-ui` snapshots. Everything else is ready: the Release workflow and CI both read `publish` from `Cargo.toml` and start publishing as soon as it is gone.

1. **Switch to the published Rune.** In `Cargo.toml`, replace the two Rune lines, keeping their features, and delete the whole `[patch.crates-io]` table:

   ```toml
   rune = { package = "rune-ui", version = "=0.0.0-dev.N", default-features = false, features = [...] }
   rune-kit-core = { package = "rune-ui-kit-core", version = "=0.0.0-dev.N", default-features = false, features = ["chart"] }
   ```

   Pin the exact snapshot, since dev versions can break between snapshots. Do the same in `starter/Cargo.toml`. The library name stays `rune`, so no source changes are needed.
2. **Turn publishing on.** Delete `publish = false` and its comment, then run `cargo update -p rune-ui` and `cargo publish --locked --dry-run`.
3. **Update the install docs.** Change the `cargo add … --git … --tag` lines in the README and `docs/content/{index.mdx,quickstart.md,custom-components.md}` to `cargo add openui-rune`, and drop the workspace-patch notes. Update the version pattern in `scripts/version.mjs` to match the new lines.
4. **Add a token before merging.** crates.io only lets an existing crate add a trusted publisher, so the first upload needs an API token. Create one on crates.io (Account Settings → API Tokens, scope `publish-new` and `publish-update`) and save it as the repository secret `CARGO_REGISTRY_TOKEN`. Add a changeset, merge, then merge the Release PR: the workflow publishes the crate along with the tag.
5. **Optionally move to trusted publishing.** On crates.io, open `openui-rune` → Settings → Trusted Publishing, add repository `Aniket-508/openui-rune` with workflow `release.yml`, then delete the `CARGO_REGISTRY_TOKEN` secret. Later releases sign in with short-lived tokens instead.
