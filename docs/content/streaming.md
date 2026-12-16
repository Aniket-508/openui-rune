---
title: Stream a response
description: Pass ordered text deltas to one session. Each push reevaluates the partial program so the view can draw before the final chunk arrives.
sidebar:
  icon: radio
---

## One ordered stream

Use the renderer directly when only one producer sends deltas at a time:

```rust
use openui_rune::Renderer;

let mut ui = Renderer::default();
ui.begin();
assert!(ui.push("root = Stack([title])\n"));
assert!(ui.push("title = TextContent(\"Ready\")"));
assert!(ui.finish());
assert!(ui.diagnostics().is_empty());
```

Call `ui.cancel()` to keep the partial view inactive. `ui.set_source(text)` replaces the response and discards edits. A `false` return means the operation was rejected. The short methods always target the current stream.

## Overlapping requests

If an older producer might still send data, retain the token from `let id = ui.begin()` with that request. Use `ui.session_mut().push(id, delta)` and `ui.session_mut().finish(id)` instead of the short methods. The examples below use this lower-level `RenderSession` API.

## Start with the layout

Write `root` first and refer to the content by name. Rune can display `title` before the statement for `detail` is available. Chunks don't need to end on statement boundaries.

```rust
use openui_rune::{Library, Phase, RenderSession};

let mut reply = RenderSession::new(Library::default());
let id = reply.begin();
assert!(reply.push(id, "root = Stack([title, detail])\n"));
assert!(reply.push(id, "title = TextContent(\"Weekly orders\")\n"));
assert!(reply.push(id, "detail = TextContent(\"East"));
assert!(reply.push(id, " coast: 245\")\n"));
assert!(reply.finish(id));
assert_eq!(reply.phase(), Phase::Finished);
assert!(reply.diagnostics().is_empty());
```

In a real app, decode the transport first. Pass only newly received UTF-8 text to `push`, not JSON envelopes or the entire response so far. Preserve spaces and line breaks. Batch small deltas once per frame and let Rune redraw between batches. The [chat sample](https://github.com/Aniket-508/openui-rune/blob/main/examples/chat.rs) uses `split_inclusive('\n')` to preserve statement boundaries during replay.

## End or cancel

| Call | Effect |
| --- | --- |
| `begin()` | Clears the previous mount and returns a new `StreamId`. The session enters `Streaming`. |
| `push(id, delta)` | Appends to that stream. Inputs can be edited while more content arrives. Buttons remain disabled. |
| `finish(id)` | Finalizes the parser. In `Finished`, buttons with actions can run and authorized queries can start. |
| `cancel(id)` | Leaves the last partial view visible but inactive. The session enters `Cancelled`. |

Keep the ID with the request that created it. If the user changes prompts, stop the old network request and begin a new stream. Late `push`, `finish` and `cancel` calls for the old ID return `false`; they cannot write into its replacement.

Stop feeding a stream when `push` returns `false`. An OpenUI program is limited to **1 MiB** of UTF-8 source. Exceeding that limit cancels the session and reports `limit-exceeded`.

## Inspect diagnostics

An accepted `finish` means the session processed the end of the response, not that every statement was valid. Check `diagnostics()` for the current issues. `take_diagnostics()` reports changes only: `None` means unchanged and `Some(&[])` means the previous issues cleared.

```rust
if let Some(issues) = reply.take_diagnostics() {
    for issue in issues {
        eprintln!("{}: {}", issue.code, issue.message);
    }
}
```

Use `statement_id`, `component`, `path` and `hint` when present to point the author to the source of a problem. A forward reference can resolve later in the stream, so avoid treating missing content as a final error before `finish`.

## Replace, edit or restore

- `replace(source)` loads a new complete reply and discards old user state.
- `update(source)` replaces the full source of the **same** reply while retaining edits and control identity.
- `apply_patch(patch)` merges changed statements into a finished reply. Collect the entire edit before applying it. Don't call `begin()` for an edit you intend to merge.
- `stored_message()` encodes the program and form state. `load_message(text)` restores a compatible saved reply. An unfinished marked reply is display-only. Treat saved field values as user data.

## Generate a matching system prompt

For a live model, describe the components this renderer actually supports. From the repository root, export the same ordered library specification the parser uses and pipe it into the bundled prompt generator. This step needs Node.js and pnpm; running the desktop renderer does not.

```sh
pnpm install
cargo run --locked --quiet --example spec | node prompt/generate.mjs > system-prompt.txt
```

Use the resulting text as the model's system prompt on your server. The [generator](https://github.com/Aniket-508/openui-rune/blob/main/prompt/generate.mjs) includes form and chart examples. Keep property order intact if you transport the spec through another service: it determines each component's positional arguments. Keep model credentials and [tool authorization](/actions) in the host, not in `.oui` source.
