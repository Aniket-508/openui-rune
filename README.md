# OpenUI for Rune

**A native [Rune](https://github.com/anomalyco/rune) renderer for [OpenUI Lang](https://www.openui.com/docs/openui-lang/syntax).** It turns a model's OpenUI answer into real Rune views while the answer streams in: no webview, no JavaScript runtime, no API key. Think `@openuidev/react-lang`, but for Rust desktop and WebAssembly apps built with Rune.

[**Open the playground**](https://openui-rune.vercel.app/playground/) · [Documentation](https://openui-rune.vercel.app/) · [Watch the demo (MP4)](media/demo.mp4?raw=true) · [Run it locally](#run-it-locally)

[![Native chat demo: the weekly orders chart streams in, switches to East coast, then shows the same data as a table. The OpenUI source and live region binding are visible alongside it.](media/preview.gif)](media/demo.mp4?raw=true)

## Highlights

- **Full language runtime.** Passes all 59 official OpenUI Lang 1.0 conformance fixtures and implements the 1.1 additions: line-based fence extraction, rounding over lists, expression state defaults, and chained queries with `query-cycle` detection.
- **Real streaming.** Every chunk re-renders the parsed prefix. Widgets keep their identity, focus, typed text and selected tab while later statements arrive.
- **The official component library.** 42 components with the same names and positional signatures as the official OpenUI React library, so output written for the official system prompt renders unchanged. Each one draws with native Rune Kit widgets.
- **Your own components.** Register a Rust view with a typed signature; it joins the parser, the validator and the exported LibrarySpec in one step.
- **Safe with untrusted output.** `#![forbid(unsafe_code)]`, bounded parsing and evaluation, drop-and-render error recovery, and a panicking custom view shows an error instead of crashing the host.

## Install

Requires Rust 1.88 or later. Already using Rune at revision `700d8b3` with its workspace patches? Add the renderer:

```sh
cargo add openui-rune --git https://github.com/Aniket-508/openui-rune --tag v0.1.0
```

**New project?** Copy the [starter manifest](starter/Cargo.toml) or follow the [installation guide](https://openui-rune.vercel.app/quickstart). Rune is pre-release, and Cargo doesn't inherit its five `[patch.crates-io]` entries from dependencies, so your workspace root needs the [same patches and Rune revision](starter/Cargo.toml). Use the re-exported `openui_rune::rune` and `openui_rune::kit` to avoid mismatched types. The crate installs from Git, not crates.io.

## Render a streamed answer

```rust
use openui_rune::{Renderer, rune::{self, AppSpec}};

fn init() -> Renderer {
    let mut ui = Renderer::default();
    ui.begin();
    // Feed model deltas as they arrive; the view updates after each push.
    ui.push("root = Stack([title, add])\n$count = 0\n");
    ui.push("title = TextContent(\"Guests: \" + $count)\n");
    ui.push("add = Button(\"Add guest\", @Set($count, $count + 1))");
    ui.finish();
    ui
}

fn main() {
    rune::run(AppSpec::new("Guests", (400., 240.), init, Renderer::view));
}
```

Keep one `Renderer` per reply, not per frame. Use `set_source` for a complete answer. In your host loop, `drain_events()` returns `@ToAssistant` messages, form submissions, URLs and custom actions, and `diagnostics()` returns parser, validation and runtime problems. For overlapping producers, use [stream IDs](https://openui-rune.vercel.app/streaming).

## Register a native component

```rust
use openui_rune::{ComponentDef, Library, Param, Renderer, Type, rune};

let mut library = Library::default();
library.register(
    ComponentDef::new("Badge", "Display a status")
        .param(Param::required("label", Type::String)),
    |props, kit| rune::text(props.string("label")).font(kit.ty.ui),
)?;

let spec = library.spec(); // Ordered LibrarySpec for generateSystemPrompt on your server.
let mut ui = Renderer::new(library);
ui.set_source(r#"root = Stack([Badge("Ready")])"#);
```

The [standalone starter](starter/src/main.rs) depends only on the Git tag: its custom view reacts to local state and a button sends the current value to Rust. See [custom components](https://openui-rune.vercel.app/custom-components) and [embedding in larger apps](https://openui-rune.vercel.app/embedding).

## Spec coverage

The [conformance harness](tests/conformance.rs) runs the official fixtures unmodified, both as a batch parse and chunk by chunk, plus the recorded interaction replays.

| Area ([language.md](https://github.com/thesysdev/openui/blob/main/spec/language.md)) | Official fixtures | Status |
| --- | --- | --- |
| Grammar (§1) | 7 | ✅ all pass, plus 1.1 fence rules |
| Entry and references (§2) | 7 | ✅ all pass |
| Evaluation and built-ins (§3) | 9 | ✅ all pass, plus 1.1 list rounding |
| Streaming (§4) | 4 | ✅ all pass |
| State, forms and validation (§5) | 5 | ✅ all pass, plus 1.1 expression defaults |
| Queries, mutations and actions (§6) | 10 | ✅ all pass, including chained queries and `query-cycle` |
| Incremental editing (§7) | 5 | ✅ all pass |
| Errors and recovery (§8) | 12 | ✅ all pass |
| **Total** | **59** | **59 / 59** |

Components follow the official `openuiLibrary`:

| Group | Components |
| --- | --- |
| Layout | `Stack`, `Card`, `Tabs`, `TabItem`, `Accordion`, `AccordionItem`, `Steps`, `StepsItem`, `Separator` |
| Content | `CardHeader`, `TextContent`, `MarkDownRenderer`, `Callout`, `Image`, `CodeBlock` |
| Data | `Table`, `Col`, `Tag`, `TagBlock`, `ListBlock`, `ListItem`, `FollowUpBlock`, `FollowUpItem` |
| Charts | `BarChart`, `HorizontalBarChart`, `LineChart`, `PieChart`, `Series` |
| Forms | `Form`, `FormControl`, `Input`, `TextArea`, `Select`, `SelectItem`, `CheckBoxGroup`, `CheckBoxItem`, `RadioGroup`, `RadioItem`, `SwitchGroup`, `SwitchItem` |
| Buttons | `Buttons`, `Button` |

`Image` shows a framed placeholder with its alt text, because Rune has no network image loader yet. The [component reference](https://openui-rune.vercel.app/components) lists every signature and the official components not rendered yet.

## How streaming works

```mermaid
flowchart LR
  model[Model deltas] --> push[Renderer::push]
  push --> parser[Streaming parser<br/>completed statements cached]
  parser --> eval[Evaluate with state]
  eval --> mount[Mount tree<br/>path-stable keys]
  mount --> view[Native Rune views]
  view -->|edits, clicks| state[(State store)]
  state --> eval
  view -->|events| host[Your host]
```

- Completed statements are parsed once and cached; each push adds the new text, re-evaluates and re-renders. The unfinished tail renders as far as it is valid, and a reference to a statement that hasn't arrived yet renders nothing until it does.
- Widget keys come from the component's path (parent, slot, statement), never from the parse revision. Text fields keep caret and focus, tabs keep their selection, and user-entered values survive every re-parse and later edits.
- Buttons enable and queries run only after `finish()`, as section 4 of the spec requires. A cancelled stream stays visible but inert.

## Run it locally

Install [Rust via rustup](https://rustup.rs/) and Git. From the repository root:

```sh
cargo run --locked --example chat
```

The first build downloads dependencies. After that the demo runs offline with no API key. It matches prompts to bundled responses and streams them one line at a time. The controls, validation, calculations and events are real; there is no live inference.

| [Orders](examples/insights.oui) | [Sign up](examples/signup.oui) | [Tickets](examples/tickets.oui) |
| --- | --- | --- |
| [![East coast chart showing 245 orders](media/orders.png)](media/orders.png) | [![Completed sign-up form with structured host event](media/signup.png)](media/signup.png) | [![Four demo night tickets with a calculated total of $96](media/tickets.png)](media/tickets.png) |
| Choose **East coast**: the total drops from 421 to 245 without another model call. Switch to **Table** for the daily counts. | Type “Make a signup form.” Submit it empty, then fill it in. Inspect the event sent to the host. | Add two guests and confirm. Watch `$guests` and the total change together. |

Open any `.oui` program in the standalone renderer, for example the [showcase](examples/showcase.oui) that uses every component family:

```sh
OPENUI_FILE=examples/showcase.oui cargo run --locked --example renderer
```

## Runtime and host responsibilities

`Renderer` uses the [bundled Rust runtime](vendor/openui), a fork of [openui-rs](https://github.com/voxell-tech/openui-rs) extended for conformance, query dependencies and patch merging. Nothing else needs installing. For custom Kit themes or shared overlays, pass `session()` and `session_mut()` to the low-level `render` function. Tools are disabled by default: the host owns model requests, authorization, storage and real-world effects.

## Contributing

The repository is a Cargo workspace for the crate and the WebAssembly playground, plus a pnpm workspace for the [Blume](https://useblume.dev/) docs and the prompt generator. CI runs rustfmt, clippy with `-D warnings`, all tests, doc tests and an independent Git consumer build. [Sampo](https://github.com/bruits/sampo) versions the crate. See [CONTRIBUTING.md](CONTRIBUTING.md).

To record the demo, the [input script](examples/chat-demo.json) drives the desktop example through Rune's headless renderer (needs FFmpeg with H.264):

```sh
cargo run --locked --example chat -- \
  --script examples/chat-demo.json --size 1200x800 --scale 1.5 \
  --fps 24 --duration 25 --pointer --video demo.mp4
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option. The conformance fixtures are © OpenUI contributors under the MIT license.
