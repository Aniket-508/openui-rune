---
title: Quickstart
description: Create a Rune app that renders OpenUI Lang, using stable Rust and Git.
sidebar:
  icon: terminal
---

You need [Rust](https://rustup.rs/) and [Git](https://git-scm.com/downloads). No Node, no API key.

## Create the project

Run this outside any existing Cargo workspace:

```sh
cargo new rune-status
cd rune-status
```

## Set up the manifest

Replace `Cargo.toml`:

```toml Cargo.toml
[package]
name = "rune-status"
version = "0.1.0"
edition = "2024"
publish = false

[dependencies]
openui-rune = { git = "https://github.com/Aniket-508/openui-rune", tag = "v0.4.0" }

# Rune is pre-release. These overrides belong at the consuming workspace root.
[patch.crates-io]
winit = { git = "https://github.com/anomalyco/rune", rev = "700d8b338ddfba20996ddef1f444b7e78ae9342c" }
sctk-adwaita = { git = "https://github.com/anomalyco/rune", rev = "700d8b338ddfba20996ddef1f444b7e78ae9342c" }
parley_engine = { git = "https://github.com/anomalyco/rune", rev = "700d8b338ddfba20996ddef1f444b7e78ae9342c" }
wgpu-hal = { git = "https://github.com/anomalyco/rune", rev = "700d8b338ddfba20996ddef1f444b7e78ae9342c" }
naga = { git = "https://github.com/anomalyco/rune", rev = "700d8b338ddfba20996ddef1f444b7e78ae9342c" }

[profile.dev]
debug = 0
incremental = false
```

Rune builds on [its own forks](https://github.com/anomalyco/rune#add-it) of these crates. Cargo only reads patches from the workspace root, so they go in your manifest. In an existing workspace, merge them into the root's patch table. The `[profile.dev]` lines are optional and speed up debug builds.

## Write the app

Replace `src/main.rs`:

```rust src/main.rs
use openui_rune::{Renderer, rune::{self, AppSpec}};

fn init() -> Renderer {
    let mut ui = Renderer::default();
    ui.set_source(r#"root = Stack([title, add])
$count = 0
title = TextContent("Guests: " + $count)
add = Button("Add guest", @Set($count, $count + 1))"#);
    ui
}

fn main() {
    rune::run(AppSpec::new("Guests", (400., 240.), init, Renderer::view));
}
```

Use the `rune` that `openui_rune` re-exports. It always matches the renderer's types.

## Run it

```sh
cargo run
```

The first build is slow. Then a window opens. Press **Add guest** and the count goes from 0 to 1, with no network request.

The full [starter](https://github.com/Aniket-508/openui-rune/tree/v0.4.0/starter) adds a [custom component](/custom-components) and prints the events the reply sends to your app.

## Add it to an existing app

Your workspace must use Rune revision [700d8b3](https://github.com/anomalyco/rune/tree/700d8b338ddfba20996ddef1f444b7e78ae9342c) with the patches above. Then:

```sh
cargo add openui-rune --git https://github.com/Aniket-508/openui-rune --tag v0.4.0
```

Mount the reply with [`Renderer::embed`](/embedding). On another Rune revision, move the whole workspace to this one first. Types from two revisions don't mix, even when both are called `El`.

## Try the examples

The <a href="/playground/" data-astro-reload>playground</a> runs the renderer in your browser.

| Example | Do this | You should see |
| --- | --- | --- |
| <a href="/playground/#insights" data-astro-reload>Orders</a> | Pick **East coast**, then **Table**. | The total drops from 421 to 245. The chart and table share the data. |
| <a href="/playground/#signup" data-astro-reload>Sign up</a> | Submit empty, then fill in a name and an email. | The first submit fails validation. The second sends an event. |
| <a href="/playground/#tickets" data-astro-reload>Tickets</a> | Add two guests, then confirm. | The total reaches \$96. The source still says `$guests = 2`; the live value is `4`. |

The same examples run natively from the repository:

```sh
git clone https://github.com/Aniket-508/openui-rune.git
cd openui-rune
cargo run --locked --example chat
```

The chat streams four bundled replies line by line and works offline after the first build. To open one program on its own:

```sh
OPENUI_FILE=examples/tickets.oui cargo run --locked --example renderer
```

The file is read once at startup. Without `OPENUI_FILE` you get the sign-up form.
