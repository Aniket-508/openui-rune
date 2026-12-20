<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="media/logo-dark.png">
    <img src="media/logo-light.png" alt="OpenUI for Rune" width="440">
  </picture>
</p>

<p align="center">
  <b>A native Rust renderer for <a href="https://www.openui.com/docs/openui-lang/syntax">OpenUI Lang</a>.</b><br>
  It streams a model's answer into real <a href="https://github.com/anomalyco/rune">Rune</a> views, with no webview and no JavaScript runtime.
</p>

<p align="center">
  <a href="https://github.com/Aniket-508/openui-rune/actions/workflows/ci.yml"><img src="https://github.com/Aniket-508/openui-rune/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="https://github.com/Aniket-508/openui-rune/releases/latest"><img src="https://img.shields.io/github/v/release/Aniket-508/openui-rune?color=ef5025&label=release" alt="Latest release"></a>
  <a href="#spec-coverage"><img src="https://img.shields.io/badge/OpenUI_Lang_1.0-59%2F59_fixtures-2ea44f" alt="OpenUI Lang conformance: 59 of 59 fixtures"></a>
  <img src="https://img.shields.io/badge/rust-1.98%2B-18151a?logo=rust" alt="Rust 1.98+">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="License: MIT"></a>
</p>

<p align="center">
  <a href="https://openui-rune.vercel.app/playground/"><b>Playground</b></a> ·
  <a href="https://openui-rune.vercel.app/">Docs</a> ·
  <a href="media/demo.mp4?raw=true">Demo video</a> ·
  <a href="starter/">Starter</a>
</p>

<p align="center">
  <a href="media/demo.mp4?raw=true"><img src="media/preview.gif" alt="Native chat demo: the weekly orders chart streams in, switches to East coast, then shows the same data as a table." width="820"></a>
</p>

---

## Why OpenUI for Rune

It works like `@openuidev/react-lang`, but for Rust desktop and WebAssembly apps.

- ⚡ **Streams for real.** Each chunk re-renders the parsed prefix. Focus, typed text and the selected tab survive every update.
- ✅ **Spec complete.** Passes all 59 official OpenUI Lang 1.0 conformance fixtures, plus the 1.1 additions.
- 🧩 **Official components.** 42 components with the official names and signatures, so output from the official prompt renders unchanged.
- 🦀 **Your own views.** Register a Rust view with a typed signature. The parser, validator and exported `LibrarySpec` all pick it up.
- 🛡️ **Bounded parsing.** Uses `#![forbid(unsafe_code)]`. Invalid statements are dropped while the rest still renders. Custom view panics show a fallback only on unwinding builds. Use `Library::builder().register_fallible(...)` for expected errors, including on WebAssembly.

## Quick start

```sh
cargo add openui-rune --git https://github.com/Aniket-508/openui-rune --tag v0.5.0
```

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

> [!NOTE]
> Rune is pre-release, so the crate installs from Git, not crates.io. Your workspace root needs Rune revision `700d8b3` and its five `[patch.crates-io]` entries, because Cargo doesn't inherit patches from dependencies. Copy them from the [starter manifest](starter/Cargo.toml) or follow the [installation guide](https://openui-rune.vercel.app/quickstart).

Keep one `Renderer` per reply. In your host loop:

- `drain_events()` returns `@ToAssistant` messages, form submissions, URLs and custom actions.
- `diagnostics()` returns parser, validation and runtime problems.
- `set_source()` renders a complete answer in one call.

Use `ui.push_many(deltas)` to process a frame's worth of tokens together. For overlapping producers, see [stream IDs](https://openui-rune.vercel.app/streaming).

**Headless use:** Set `default-features = false` on the dependency to validate, replay and interact with replies through `RenderSession` without compiling Rune. Use `Library::builder().define(...)` or `define_field(...)` to match a native app's custom schema. The default `native` feature adds Rune, `Renderer`, view callbacks and themes.

## Custom components

```rust
use openui_rune::{ComponentDef, Library, Param, Renderer, Type, rune};

let mut library = Library::default();
library.register(
    ComponentDef::new("Badge", "Display a status")
        .param(Param::required("label", Type::String)),
    |props, kit| rune::text(props.string("label")).font(kit.ty.ui),
)?;

let spec = library.spec(); // Send to generateSystemPrompt on your server.
let mut ui = Renderer::new(library);
ui.set_source(r#"root = Stack([Badge("Ready")])"#);
```

Guides: [custom components](https://openui-rune.vercel.app/custom-components) · [embedding in larger apps](https://openui-rune.vercel.app/embedding) · [standalone starter](starter/src/main.rs)

## Spec coverage

The [conformance harness](tests/conformance.rs) runs every unmodified official fixture through the renderer's own session. Fixtures with recorded chunks also stream chunk by chunk, and the 12 recorded interaction replays click and type through the live page. The language core is [openui-lang](https://crates.io/crates/openui-lang), a port of OpenUI's `@openuidev/lang-core`.

| Area ([language.md](https://github.com/thesysdev/openui/blob/main/spec/language.md)) | Fixtures | Result |
| --- | :---: | --- |
| Grammar (§1) | 7 | ✅ plus 1.1 fence rules |
| Entry and references (§2) | 7 | ✅ |
| Evaluation and built-ins (§3) | 9 | ✅ plus 1.1 list rounding |
| Streaming (§4) | 4 | ✅ |
| State, forms and validation (§5) | 5 | ✅ plus 1.1 expression defaults |
| Queries, mutations and actions (§6) | 10 | ✅ including chained queries and `query-cycle` |
| Incremental editing (§7) | 5 | ✅ |
| Errors and recovery (§8) | 12 | ✅ |
| **Total** | **59** | **59 / 59** |

<details>
<summary><b>All 42 components</b>, matching the official <code>openuiLibrary</code></summary>

<br>

| Group | Components |
| --- | --- |
| Layout | `Stack` `Card` `Tabs` `TabItem` `Accordion` `AccordionItem` `Steps` `StepsItem` `Separator` |
| Content | `CardHeader` `TextContent` `MarkDownRenderer` `Callout` `Image` `CodeBlock` |
| Data | `Table` `Col` `Tag` `TagBlock` `ListBlock` `ListItem` `FollowUpBlock` `FollowUpItem` |
| Charts | `BarChart` `HorizontalBarChart` `LineChart` `PieChart` `Series` |
| Forms | `Form` `FormControl` `Input` `TextArea` `Select` `SelectItem` `CheckBoxGroup` `CheckBoxItem` `RadioGroup` `RadioItem` `SwitchGroup` `SwitchItem` |
| Buttons | `Buttons` `Button` |

Rune has no network image loader yet, so `Image` shows a framed placeholder with its alt text. The [component reference](https://openui-rune.vercel.app/components) lists every signature, along with the official components that aren't rendered yet.

</details>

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

- **Incremental.** Completed statements are parsed once. The unfinished tail renders as far as it is valid. A reference to a statement that hasn't arrived yet renders nothing until it arrives.
- **Stable identity.** Widget keys come from the component's path, never from the parse revision. Caret, focus, selected tab and typed values survive every re-parse.
- **Spec-timed actions.** Buttons enable and queries run only after `finish()`, as §4 requires. A cancelled stream stays visible but can't be used.

## Run the demo

Install Rust and run the demo. It works offline with no API key, replaying bundled responses one line at a time:

```sh
cargo run --locked --example chat
```

| [Orders](examples/insights.oui) | [Sign up](examples/signup.oui) | [Tickets](examples/tickets.oui) |
| :---: | :---: | :---: |
| [![East coast orders: 245, shown as a daily table](media/orders.png)](media/orders.png) | [![Completed sign-up form with structured host event](media/signup.png)](media/signup.png) | [![Four demo night tickets with a calculated total of $96](media/tickets.png)](media/tickets.png) |
| Choose a region: the data updates with no model call | Validation, then a typed host event | `$guests` and the total stay in sync |

Open any `.oui` file in the standalone renderer, such as the [showcase](examples/showcase.oui) that uses every component family:

```sh
OPENUI_FILE=examples/showcase.oui cargo run --locked --example renderer
```

<details>
<summary><b>Runtime and host responsibilities</b></summary>

<br>

`Renderer` runs on [openui-lang](https://crates.io/crates/openui-lang), a Rust port of OpenUI's `@openuidev/lang-core` that parses, evaluates and runs the program: state, forms, queries, mutations, actions and edit merging. This crate mounts its pages as native Rune views, owns the widget state and connects effects to the host. It is re-exported as `openui_rune::openui_lang` for advanced use. Nothing else needs installing.

For custom Kit themes or shared overlays, pass `session()` and `session_mut()` to the low-level `render` function.

Tools are disabled by default. The host owns model requests, authorization, storage and real-world effects.

</details>

<details>
<summary><b>Contributing and recording the demo</b></summary>

<br>

This repository has two workspaces:

- A Cargo workspace for the crate and the WebAssembly playground.
- A pnpm workspace for the [Blume](https://useblume.dev/) docs and the prompt generator.

CI runs rustfmt, clippy with `-D warnings`, all tests, doc tests and a build of an independent Git consumer. [Sampo](https://github.com/bruits/sampo) handles versioning. See [CONTRIBUTING.md](CONTRIBUTING.md).

The [input script](examples/chat-demo.json) records the demo through Rune's headless renderer. It needs FFmpeg with H.264:

```sh
cargo run --locked --example chat -- \
  --script examples/chat-demo.json --size 1200x800 --scale 1.5 \
  --fps 24 --duration 25 --pointer --video demo.mp4
```

</details>

## License

[MIT](LICENSE). The [conformance fixtures](tests/fixtures/LICENSE) are © OpenUI contributors under MIT.
