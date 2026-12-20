---
title: Stream a response
description: Feed a reply to the renderer as it arrives and draw each partial program.
sidebar:
  icon: radio
---

## Stream a reply

```rust
use openui_rune::Renderer;

let mut ui = Renderer::default();
ui.begin();
assert!(ui.push("root = Stack([title, detail])\n"));
assert!(ui.push("title = TextContent(\"Weekly orders\")\n"));
assert!(ui.push("detail = TextContent(\"East"));
assert!(ui.push(" coast: 245\")\n"));
assert!(ui.finish());
assert!(ui.diagnostics().is_empty());
```

Each `push` reparses what has arrived and redraws, so chunks can split statements anywhere. Push only the new decoded text, not JSON envelopes or the whole reply so far. Use `ui.push_many(deltas)` once per frame to refresh at most once, without joining the strings yourself. Flush the last batch before `finish()`.

`ui.session_mut().push_many(id, deltas)` also checks the stream ID. If a new `]]>openui:content` section replaces an earlier attempt, the session drops discarded defaults but keeps edits the user made while streaming.

## What shows mid-stream

Prompt the model to write `root` first and refer to content by name. Rune draws `title` before `detail` arrives.

| Phase | Entered by | Inputs | Buttons and queries |
| --- | --- | --- | --- |
| `Streaming` | `begin()` | Editable | Off |
| `Finished` | `finish()` | Editable | On |
| `Cancelled` | `cancel()` | Off | Off |

`begin()` clears the previous reply. `cancel()` leaves the partial view on screen. Read the phase with `ui.session().phase()`.

## Handle overlapping requests

`Renderer::push`, `finish` and `cancel` always target the latest stream. If an old request might still deliver text, keep the `StreamId` from `let id = ui.begin()` with that request and call `ui.session_mut().push(id, delta)` and `ui.session_mut().finish(id)`. Once a newer `begin()` runs, calls with the old ID return `false` and can't touch the new reply.

## Limits and diagnostics

A reply can be at most 1 MiB of source. Going over cancels the stream and reports `limit-exceeded`. Stop feeding a stream once `push` returns `false`.

`finish` returning `true` means the stream ended, not that every statement was valid. Check `diagnostics()`. On a session, `take_diagnostics()` returns `None` when nothing changed, and `Some(&[])` once earlier problems clear. Each issue has a `code` and `message`, and often a `statement_id` or `hint`. Content that is missing mid-stream may still arrive, so wait for `finish` before calling it an error.

## Replace, edit or restore

These `RenderSession` methods are reached through `session_mut()`:

- `replace(source)` loads a new complete reply and drops user input. `Renderer::set_source` calls it.
- `update(source)` swaps in the full source of the same reply and keeps user input.
- `apply_patch(patch)` merges changed statements into a finished reply. Collect the whole edit first, and don't call `begin()` for it.
- `stored_message()` saves the program with what the user changed, and `load_message(text)` restores it. A reply saved mid-stream loads as display-only.

## Generate a matching system prompt

From the repository root, export the library spec and pipe it into the bundled generator. This needs Node.js and pnpm:

```sh
pnpm install
cargo run --locked --quiet --example spec | node prompt/generate.mjs > system-prompt.txt
```

Use the output as the model's system prompt on your server. If you [registered views](/custom-components), pipe in your own `library.spec()` instead, with its property order intact. Keep model keys and [tool authorization](/actions) on the host.
