# OpenUI for Rune

**Render [OpenUI Lang](https://www.openui.com/docs/openui-lang/syntax) in your [Rune](https://github.com/anomalyco/rune) app.** `openui-rune` is a Rust library for complete or streaming responses. Use 16 built-in components or register your own native views. Desktop rendering needs no webview, JavaScript runtime or API key.

[**Open the playground**](https://openui-rune.vercel.app/playground/) · [Documentation](https://openui-rune.vercel.app/) · [Watch the 25-second demo (MP4)](media/demo.mp4?raw=true) · [Run it locally](#run-it-locally)

## Install

Already using Rune at revision `700d8b3` with its workspace patches? Add the renderer:

```sh
cargo add openui-rune --git https://github.com/Aniket-508/openui-rune --tag v0.1.0
```

**New project?** Copy the [starter manifest](starter/Cargo.toml) or follow the [installation guide](https://openui-rune.vercel.app/quickstart). Rune is pre-release: Cargo doesn't inherit its five `[patch.crates-io]` entries from dependencies. Your workspace root needs the [same patches and Rune revision](starter/Cargo.toml). Use `openui_rune::rune` and `openui_rune::kit` to avoid mismatched types. This release installs from Git, not crates.io.

## Render a response

```rust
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

Keep one renderer per reply, not per frame. Call `begin()`, `push(delta)` and `finish()` for an ordered stream. Use `drain_events()` in your host to handle submissions and `diagnostics()` to inspect problems. For concurrent producers, use [stream IDs](https://openui-rune.vercel.app/streaming).

## Register a native component

```rust
use openui_rune::{ComponentDef, Library, Param, Renderer, Type, rune};

let mut library = Library::default();
library.register(
    ComponentDef::new("Badge", "Display a status")
        .param(Param::required("label", Type::String)),
    |props, kit| rune::text(props.string("label")).font(kit.ty.ui),
).unwrap();

let spec = library.spec(); // Send this ordered LibrarySpec to your prompt generator.
let mut ui = Renderer::new(library);
ui.set_source(r#"root = Stack([Badge("Ready")])"#);
```

The [standalone app](starter/src/main.rs) uses only the Git dependency. Its custom view reacts to local state and a button sends the current value to Rust. See [custom components](https://openui-rune.vercel.app/custom-components) and [embedding in larger apps](https://openui-rune.vercel.app/embedding).

## Demo

[![Native chat demo: the weekly orders chart streams in, switches to East coast, then shows the same data as a table. The OpenUI source and live region binding are visible alongside it.](media/preview.gif)](media/demo.mp4?raw=true)

The left pane is the chat. The right pane shows the exact program being parsed, plus live state and events. Change the region and the chart updates **without another model call**.

## Run it locally

Install [Rust via rustup](https://rustup.rs/) and Git. From the repository root:

```sh
cargo run --locked --example chat
```

The first build downloads dependencies. After that, the demo runs offline with no API key. It matches prompts to three bundled responses and streams them one line at a time. The controls, validation, calculations, and events are real. There is no live inference, registration service, or checkout.

| [Orders](examples/insights.oui) | [Sign up](examples/signup.oui) | [Tickets](examples/tickets.oui) |
| --- | --- | --- |
| [![East coast chart showing 245 orders](media/orders.png)](media/orders.png) | [![Completed sign-up form with structured host event](media/signup.png)](media/signup.png) | [![Four demo night tickets with a calculated total of $96](media/tickets.png)](media/tickets.png) |
| **0:00** · Choose **East coast**. The total drops from 421 to 245. Switch to **Table** to inspect the daily counts. | **0:08** · Type “Make a signup form.” Submit it empty, then fill it in. Inspect the event sent to the host. | **0:18** · Choose **Tickets**. Add two guests and confirm. Watch `$guests` and the total change together. |

Select a heading to read its OpenUI program, or a screenshot to open it full size.

## Try your own response

Choose **Copy source** in the chat, save it as a `.oui` file, and open it with the standalone renderer. For example:

```sh
OPENUI_FILE=examples/tickets.oui cargo run --locked --example renderer
```

The ticket calculator is defined in the response itself. Here's a smaller version you can save and run:

```text
root = Stack([total, add])
$guests = 2
total = TextContent("Total: $" + $guests * 24, "large-heavy")
add = Button("Add guest", @Set($guests, $guests + 1))
```

## Runtime and host responsibilities

`Renderer` uses the [bundled Rust runtime](vendor/openui/Cargo.toml). You don't need to install a separate language crate. For custom Kit themes or shared overlays, pass `session()` and `session_mut()` through the low-level `render` accessors. See the [standalone viewer](examples/renderer.rs) and [chat inspector](examples/chat.rs). Tools are disabled by default. The host owns model requests, authorization, storage and real-world effects.

## Release a version

Releases use [Changesets](https://github.com/changesets/changesets) and GitHub tags. Node is needed for maintainers, not Rust consumers.

1. Run `npm ci` at the repository root, then `npm run changeset`. Choose the bump for `openui-rune`, describe the user-facing change and include the generated `.changeset/*.md` in your PR.
2. When ready to release, run `npm run version-packages` on the latest `main`. Changesets consumes the pending entries, updates `CHANGELOG.md` and synchronizes the Cargo package, lockfiles, starter and installation examples. Review the diff and run `npm run check-version`.
3. Merge the version changes to `main`. After the independent consumer tests pass, GitHub Actions creates the `vX.Y.Z` tag and release from the newest changelog entry. Nothing is published to npm or crates.io.

## Build the docs and web playground

The [Blume](https://useblume.dev/) site uses Astro. The playground runs this crate in WebAssembly, with the same three `.oui` files as the desktop demo. Edits, validation, and host events stay in your browser.

With Node.js 22.19+ and Rust installed, run from the repository root:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
npm --prefix docs ci
npm --prefix docs run dev
```

Use `npm --prefix docs run build` for the static site. Deploy **only `docs/dist/`** to Vercel. The build compiles the Rust playground before generating the docs, so no Rust toolchain is needed on the host.

## Record the demo

The [input script](examples/chat-demo.json) drives the actual desktop example through Rune's headless renderer. Install FFmpeg with H.264 support to record it:

```sh
cargo run --locked --example chat -- \
  --script examples/chat-demo.json --size 1200x800 --scale 1.5 \
  --fps 24 --duration 25 --pointer --video demo.mp4
```

For a still image, no FFmpeg is needed:

```sh
cargo run --locked --example chat -- --scene tickets --at 3 --snap tickets.png
```

Rune's [chat example](https://github.com/anomalyco/rune/tree/dev/examples/web-hello) and [showreel](https://github.com/anomalyco/rune/tree/dev/examples/showreel) are useful references for the native composer and capture workflow.
