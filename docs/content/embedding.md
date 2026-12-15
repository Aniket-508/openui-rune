---
title: Embed a response
description: Render an OpenUI response alongside your own Rune state and receive actions without handing the model control of your app.
sidebar:
  icon: panels-top-left
---

## Store a renderer in your app

After [installing the crate](/quickstart), use `Renderer::view` when the renderer is your entire application state. If you already have an app, add a `Renderer` field instead. `Renderer::embed` uses the system theme and mounts the select overlays for you.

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
            for event in app.reply.drain_events() {
                if event.kind == "continue_conversation" && event.human_friendly_message == "Accepted" {
                    app.accepted = true;
                    return true;
                }
            }
            false
        }),
        ..AppSpec::new("Review", (400., 240.), init, view)
    });
}
```

Press **Accept**. The button emits a message, the host changes its local state, and returning `true` requests a redraw. This example changes only the label. Never treat model-generated text as authorization to perform a real transaction.

## Keep the same reply across frames

- Initialize once. `set_source` loads a **new** response and clears previous edits. Don't call it in `view`.
- Keep both accessors pointed at the same response. Use stable IDs rather than changing indices if replies can reorder.
- For a partial reply, [stream deltas](/streaming). Check `diagnostics()` for recoverable issues even when `set_source` returns `true`.
- Call `drain_events()` after interactions. For permissions, forms and tools see [Actions and forms](/actions).

## Share your theme and overlay layer

When multiple replies share one window, use the low-level `render` function and collect all overlays into one vector. This version replaces the `view` above:

```rust
fn view(app: &App, cx: &mut Cx<App>) -> El {
    use openui_rune::{kit, render};
    let theme = kit::Kit::neutral(cx.system_dark());
    let mut layers = Vec::new();
    let body = render(app, &theme, &mut layers,
        |s| s.reply.session(), |s| s.reply.session_mut());
    kit::root(body, layers)
}
```

`session()` exposes the underlying `RenderSession`. Use `session_mut()` for history, editing and host-managed tools. The [standalone viewer](https://github.com/Aniket-508/openui-rune/blob/main/examples/renderer.rs) shows scrolling and diagnostic messages. The [chat inspector](https://github.com/Aniket-508/openui-rune/blob/main/examples/chat.rs) shows the source and current state alongside the response.
