---
title: Actions and forms
description: Buttons change local state on their own and send everything else to your host.
sidebar:
  icon: mouse-pointer-click
---

## Validate a form

Open the <a href="/playground/#signup" data-astro-reload>sign-up example</a> and paste this in. Press **Submit** empty, then with `ada`, then with `ada@example.com`.

```text signup.oui
root = Stack([form])
form = Form("signup", actions, [emailField])
emailField = FormControl("Email", emailInput)
emailInput = Input("email", "you@example.com", "email", {required: true, email: true})
actions = Buttons([submitBtn, cancelBtn])
submitBtn = Button("Submit", @ToAssistant("Sign me up"), "primary")
cancelBtn = Button("Cancel", @ToAssistant("Cancel sign up"), "secondary")
```

`Form` takes the buttons before the fields. Form names, and field names within a form, must be unique.

A primary button in a form validates before it sends a message, runs a mutation or calls a custom action. If a field fails, it gets focus and nothing runs. Secondary and tertiary buttons don't validate, so **Cancel** always sends.

### Rules

Rules go in a field's `rules` slot and run in order; the first failure shows. Empty values only fail `required`.

| Rule | Passes when |
| --- | --- |
| `required: true` | Not empty. A group with nothing checked is empty. |
| `email: true` | Looks like an email. Input type `"email"` doesn't check this. |
| `url: true` | Absolute URL, like `https://example.com`. |
| `numeric: true` | Starts with a number. Check the rest in your host. |
| `min`, `max` | Number within the inclusive bounds. |
| `minLength`, `maxLength` | Length in UTF-16 code units within the bounds. |
| `pattern` | A Rust regex matches. Anchor it: `"^[0-9]{5}$"`. |

## Read events

A valid **Submit** queues this `HostEvent`, shown as JSON:

```json
{
  "type": "continue_conversation",
  "humanFriendlyMessage": "Sign me up",
  "params": {},
  "formName": "signup",
  "formState": {
    "signup": {
      "email": { "value": "ada@example.com", "componentType": "input" }
    }
  }
}
```

In Rust, `type` is `kind` and the rest are snake case. In a form, `form_state` holds just that form. Unbound edits are under the form name. Its bound fields use top-level variable names such as `$note`, with their values at the action step that emitted the event, even if the next step resets them. Outside a form, the snapshot holds the page: `$` variables, loose fields and each form by name.

Drain the queue in your [host](/embedding):

```rust
for event in reply.drain_events() {
    if event.kind == "continue_conversation" && event.form_name.as_deref() == Some("signup") {
        let email = event.form_state["signup"]["email"]["value"].as_str();
        println!("signup with email: {}", email.is_some());
    }
}
```

The queue holds 128 events; drain it often. Events come from model output, so revalidate data and check permissions before acting.

## Actions

| Action | Effect |
| --- | --- |
| `@Set($guests, $guests + 1)` | Updates local state and redraws. |
| `@Reset($guests)` | Restores the declared default, or `null`. |
| `@ToAssistant(message, context)` | Queues `continue_conversation`; `context` goes in `params.context`. |
| `@OpenUrl(url)` | Queues `open_url` with `params.url`. Only HTTP(S) URLs with a host and no credentials pass. |
| `@Run(statement)` | Asks the host to run a `Query` or `Mutation`. |

A button without an action is disabled. Chain steps with `Action([...])`.

Use `session.try_press("saveBtn")` to distinguish `PressOutcome::Executed` (dispatched, not necessarily completed), `Disabled`, `Invalid { field }` and `NotFound`. `session.press(...)` still returns `true` for a recognized button on a finished reply, even when blocked. Enter skips disabled buttons when choosing the form's first validating action.

## Run tools

Tools stay off until the host allows them. This program asks a `save` tool to store a note:

```text note.oui
root = Stack([field, saveBtn])
$note = ""
field = FormControl("Note", Input("note", "Write a note", "text", null, $note))
save = Mutation("save", {text: $note})
saveBtn = Button("Save", Action([@Run(save), @ToAssistant("Note saved"), @Reset($note)]))
```

Handle it on the `RenderSession` (`reply.session_mut()` on a `Renderer`):

1. `configure_tools(["save"])` allows the tools you support.
2. `drain_tools()` returns `ToolCall`s with `id`, `statement`, `tool`, `args` and `mutation`. Check permissions and arguments first.
3. `complete_tool(call.id, result)` reports a `Result<serde_json::Value, String>`. Results for a replaced reply are ignored.

Steps after a mutation wait for it, and a failure skips them, so the note keeps its text. Different mutations can complete in either order. A pending mutation disables another press that would run it again. The session allows 128 outstanding calls and 128 more waiting for a slot. Further calls fail with a `limit-exceeded` diagnostic. Drain again after completions to pick up waiting calls.

A `Query` runs when streaming finishes and when its inputs change. Timers use the host clock, not a clock read by the session. On desktop call `tick(std::time::Instant::now())` at the start of **every** poll, including when a tool result wakes the host. Deliver results **after** that tick so the next interval starts at completion, not the previous poll. Then check `next_wake()` and schedule a tick at that instant, or wait for input if it returns `None`.

```rust
session.tick(std::time::Instant::now());
for (id, result) in completed {
    let _ = session.complete_tool(id, result);
}
let deadline = session.next_wake();
```
