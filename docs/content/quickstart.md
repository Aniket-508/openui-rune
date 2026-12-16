---
title: Quickstart
description: Install the renderer in an existing Rune workspace or create a new app from two files. You need stable Rust and Git, not Node or an API key.
sidebar:
  icon: terminal
---

## Existing Rune app

This release targets [Rune revision 700d8b3](https://github.com/anomalyco/rune/tree/700d8b338ddfba20996ddef1f444b7e78ae9342c). If your app already uses this revision and the five patches below, run:

```sh
cargo add openui-rune --git https://github.com/Aniket-508/openui-rune --tag v0.4.0
```

Use [Renderer::embed](/embedding) in your existing view. If you're on a different Rune revision, align the Git URL and revision across the workspace first. Two Rune revisions produce different Rust types, even when both are named `El`.

## New app

Install [Rust](https://rustup.rs/) and [Git](https://git-scm.com/downloads). Start outside any existing workspace:

```sh
cargo new rune-status
cd rune-status
```

Replace `Cargo.toml` with the following. The renderer is distributed through Git, not crates.io. [Rune's forks](https://github.com/anomalyco/rune#add-it) must be patched at the **workspace root** because Cargo ignores patches declared by dependencies. If you already have a workspace, merge the entries into its existing patch table.

```toml Cargo.toml
[package]
name = "rune-status"
version = "0.1.0"
edition = "2024"

[dependencies]
openui-rune = { git = "https://github.com/Aniket-508/openui-rune", tag = "v0.4.0" }

[patch.crates-io]
winit = { git = "https://github.com/anomalyco/rune", rev = "700d8b338ddfba20996ddef1f444b7e78ae9342c" }
sctk-adwaita = { git = "https://github.com/anomalyco/rune", rev = "700d8b338ddfba20996ddef1f444b7e78ae9342c" }
parley_engine = { git = "https://github.com/anomalyco/rune", rev = "700d8b338ddfba20996ddef1f444b7e78ae9342c" }
wgpu-hal = { git = "https://github.com/anomalyco/rune", rev = "700d8b338ddfba20996ddef1f444b7e78ae9342c" }
naga = { git = "https://github.com/anomalyco/rune", rev = "700d8b338ddfba20996ddef1f444b7e78ae9342c" }
```

Replace `src/main.rs`. The re-exported `rune` uses the renderer's exact types.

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

Run `cargo run`. Press **Add guest**: the count changes from 0 to 1 without a network request. The [independent starter](https://github.com/Aniket-508/openui-rune/tree/v0.4.0/starter) goes further with a [custom view](/custom-components) and a host event.

## In your browser

Open the <a href="/playground/" data-astro-reload>playground</a> to run Rune through WebAssembly. Try the [ticket counter](/) or paste this program to bind a text field to a greeting:

```text greeting.oui
root = Stack([field, greeting])
$name = ""
field = FormControl("Name", editor)
editor = Input("name", "Type your name", "text", null, $name)
greeting = TextContent($name == "" ? "Hello!" : "Hello, " + $name + "!")
```

Type **Ada** and the last line should read **Hello, Ada!** The `null` skips the optional validation rules so `$name` lands in the fifth argument of `Input`.

## Optional: run the repository demo

Install [Rust with rustup](https://rustup.rs/) and [Git](https://git-scm.com/downloads). The repository selects stable Rust. Clone it, then run the chat example:

```sh
git clone https://github.com/Aniket-508/openui-rune.git
cd openui-rune
cargo run --locked --example chat
```

The first build downloads dependencies. The desktop app runs without a browser or JavaScript runtime. It matches prompts to three bundled programs and streams them one line at a time. After the build, you can use the examples offline.

| Choose | Try this | What to look for |
| --- | --- | --- |
| <a href="/playground/#insights" data-astro-reload>Orders</a> | Pick **East coast**, then **Table**. | The total changes from 421 to 245. The chart and table share the same data. |
| <a href="/playground/#signup" data-astro-reload>Sign up</a> | Submit empty, then enter a name and an email. | Validation blocks the first submit. The second produces a local event. |
| <a href="/playground/#tickets" data-astro-reload>Tickets</a> | Add two guests, then confirm. | The total reaches \$96. The source still says `$guests = 2`, but the current value is `4`. |

## Open a file directly

Save the greeting above as `greeting.oui` in the repository root, or choose **Copy source** in the chat and save the clipboard contents there. Save only the program, without the Markdown fences.

```sh
OPENUI_FILE=greeting.oui cargo run --locked --example renderer
```

The standalone renderer reads the file when it starts. Close and rerun it after changing the file. Omit `OPENUI_FILE` to open the built-in sign-up form. To add the same view to an app, [embed a response](/embedding).
