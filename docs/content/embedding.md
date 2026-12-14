---
title: Embed a response
description: Keep one RenderSession per reply in your app state. The session owns the program, widget state, validation and pending events.
sidebar:
  icon: panels-top-left
---

## Mount a Rune view

Start in the [repository checkout](/quickstart). Save this as `examples/counter.rs`. It uses the `rune` and `kit` re-exports from `openui_rune`, so the views and the renderer share the same types.

```rust examples/counter.rs
use openui_rune::{
    RenderSession, render,
    kit::{self, Kit},
    rune::{self, AppSpec, Cx, El, col},
};

struct App {
    reply: RenderSession,
}

fn init() -> App {
    let mut reply = RenderSession::new();
    reply.replace(include_str!("tickets.oui"));
    App { reply }
}

fn view(app: &App, cx: &mut Cx<App>) -> El {
    let kit = Kit::neutral(cx.system_dark());
    let mut overlays = Vec::new();
    let response = render(
        app, &kit, &mut overlays,
        |app| &app.reply,
        |app| &mut app.reply,
    );
    let body = col().w_full().h_full().fill(kit.c.page)
        .padding(24.).child(response);
    kit::root(body, overlays)
}

fn main() {
    rune::run(AppSpec::<App> {
        poll: Some(|app, _, _| {
            for event in app.reply.drain_events() {
                println!("{}: {}", event.kind, event.human_friendly_message);
            }
            false
        }),
        ..AppSpec::new("Tickets", (520., 540.), init, view)
    });
}
```

```sh
cargo run --locked --example counter
```

Choose **Add guest**, then **Confirm selection**. The first button updates the UI locally. The second prints `continue_conversation: Passes selected: 3` in your terminal.

## Keep state across frames

- **Initialize once.** `replace` loads a complete response and resets edits. Calling it inside `view` would overwrite the user's changes on every frame.
- **Use matching accessors.** The first closure reads a session for drawing. The second lets Rune's input handlers mutate that same session. In a conversation, give each mounted reply its own stable identity.
- **Keep overlays above the body.** Pass one overlay vector through the render calls in the frame, then hand it to `kit::root`. A select menu uses this layer to float above nearby content.
- **Drain events in the host.** `drain_events()` takes all queued events. The example returns `false` because printing doesn't change the view. If you display an event in your app, update your state and return `true` to request a redraw.

The [standalone renderer](https://github.com/Aniket-508/openui-rune/blob/main/examples/renderer.rs) adds a scrolling body and displays diagnostics. The [chat example](https://github.com/Aniket-508/openui-rune/blob/main/examples/chat.rs) feeds the view one line at a time.

## Use a separate crate

`openui-rune` is a source dependency, not a published crates.io package. For sibling checkouts, add this entry to your app's manifest:

```toml Cargo.toml
[dependencies]
openui-rune = { path = "../openui-rune" }
```

Copy the `[patch.crates-io]` section from the [renderer manifest](https://github.com/Aniket-508/openui-rune/blob/main/Cargo.toml) into your **workspace root** manifest. Cargo only applies patches from the root. Use the re-exported `openui_rune::rune` or match the pinned Rune revision in that manifest.

The example above resolves `tickets.oui` relative to its Rust file. Copy the [program](https://github.com/Aniket-508/openui-rune/blob/main/examples/tickets.oui) next to your file, or replace `include_str!` with the response text your app receives. For a reply that arrives in parts, use the [streaming API](/streaming).
