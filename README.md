# OpenUI for Rune

**Chat replies you can interact with, rendered in native Rust.** [OpenUI Lang](https://www.openui.com/docs/openui-lang/syntax) streams in as text. [Rune](https://github.com/anomalyco/rune) draws the controls as they arrive. No browser, webview, or JavaScript runtime in the desktop app.

[**Open the playground**](https://openui-rune.vercel.app/playground/) · [Documentation](https://openui-rune.vercel.app/) · [Watch the 25-second demo (MP4)](media/demo.mp4?raw=true) · [Run it locally](#run-it-locally)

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

## Embed it in a Rune app

- **Stream:** Keep one `RenderSession` per response. Call `begin()`, `push(id, delta)` for each chunk, then `finish(id)`. Use `replace(source)` for a complete response.
- **Render:** Mount `openui_rune::render` in a Rune view. See the [minimal host](examples/renderer.rs) or the [chat and source inspector](examples/chat.rs).
- **Handle actions:** Read `drain_events()` in the host. Tools are disabled by default. The host owns permissions, network requests, and any real-world effects.

See the [component catalog](src/catalog.rs) for the supported controls.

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
