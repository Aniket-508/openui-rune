---
title: Embed a response
description: Put a model reply inside your own Rune app state and handle its events in your code.
sidebar:
  icon: panels-top-left
---

## Add a renderer to your state

If the reply is your whole app, use `Renderer::view` as in the [quickstart](/quickstart). Otherwise, keep a `Renderer` field and draw it with `Renderer::embed`:

```rust src/main.rs
use openui_rune::{Renderer, rune::{self, AppSpec, Cx, El}};

struct App {
    reply: Renderer,
    accepted: bool,
}

fn init() -> App {
    let mut reply = Renderer::default();
    reply.set_source(r#"root = Stack([confirm])
confirm = Button("Accept", @ToAssistant("Accepted"))"#);
    App { reply, accepted: false }
}

fn view(app: &App, cx: &mut Cx<App>) -> El {
    if app.accepted {
        return rune::text("Accepted");
    }
    Renderer::embed(app, cx, |s| &s.reply, |s| &mut s.reply)
}

fn main() {
    rune::run(AppSpec::<App> {
        poll: Some(|app, _, _| {
            let events = app.reply.drain_events();
            app.accepted |= events.iter().any(|e| e.human_friendly_message == "Accepted");
            !events.is_empty()
        }),
        ..AppSpec::new("Review", (400., 240.), init, view)
    });
}
```

Press **Accept**. `poll` drains the event, sets your flag and returns `true` to redraw. Your code decides what an event does; model output is never permission for a real transaction.

`embed` draws with `openui_rune::theme`, the black-and-white default, light or dark to match the system.

- Call `set_source` once, not in `view`. It loads a new reply and drops user input. It returns `true` even when some statements fail, so check `diagnostics()`.
- Both accessors must always point at the same reply. Find it by a stable ID, not a list index.

To show a reply as it generates, [stream it](/streaming). For forms and tools, see [Actions and forms](/actions).

## Bring your own theme

To pick the theme, or share one overlay layer between replies, call `render` on the session:

```rust
fn view(app: &App, cx: &mut Cx<App>) -> El {
    use openui_rune::{kit, render, theme};
    let look = theme(cx.system_dark());
    let mut layers = Vec::new();
    let body = render(app, &look, &mut layers,
        |s| s.reply.session(), |s| s.reply.session_mut());
    kit::root(body, layers)
}
```

`theme(dark)` returns a plain Kit theme you can change or reuse in your own views. See the [chat example](https://github.com/Aniket-508/openui-rune/blob/main/examples/chat.rs).
