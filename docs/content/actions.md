---
title: Actions and forms
description: Use local state for changes the UI can make by itself. For anything outside the response, deliver an event or an authorized tool request to the host.
sidebar:
  icon: mouse-pointer-click
---

## Validate a form

Open the <a href="/playground/#signup" data-astro-reload>sign-up example</a> and replace its source with this shorter version. Press **Submit** while the field is empty, then try `ada` and finally `ada@example.com`.

```text signup.oui
root = Stack([form])
form = Form("signup", actions, [emailField])
emailField = FormControl("Email", emailInput)
emailInput = Input("email", "you@example.com", "email", {required: true, email: true})
actions = Buttons([submitBtn, cancelBtn])
submitBtn = Button("Submit", @ToAssistant("Sign me up"), "primary")
cancelBtn = Button("Cancel", @ToAssistant("Cancel sign up"), "secondary")
```

`Form` takes the button group **before** the field list, even though the controls appear above the buttons. Give each form a unique name and each field a unique name within its form.

A primary button inside a form checks the form's fields first and focuses the first invalid one, as the official React renderer does. If any field fails, the action doesn't run. Secondary and tertiary buttons skip validation, so in this example **Cancel** still emits an event, even for invalid or incomplete data. The fourth argument, `"normal"` or `"destructive"`, only changes the button's look.

### Available rules

Pass a rules object as the fourth argument to `Input` or `Select`. The renderer checks rules in the order supplied and displays the first failure per field. Empty values skip every rule except `required`.

| Rule | Behavior |
| --- | --- |
| `required: true` | Reject an empty value. |
| `email: true` | Check email format. The `"email"` input type alone only sets the input mode. |
| `url: true` | Require an absolute URL, such as `https://example.com`. |
| `numeric: true` | Require a parseable numeric prefix. Check the entire value in your host before using it as a number. |
| `min`, `max` | Set inclusive numeric bounds. |
| `minLength`, `maxLength` | Bound text length in UTF-16 code units. |
| `pattern` | Match a Rust regular expression. Use anchors for a full-field match, for example `"^[0-9]{5}$"`. |

## Read a host event

With a valid email, pressing **Submit** queues a `HostEvent`. This is how the event looks when serialized as JSON:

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

Read the queue in the [Rune host](/embedding). Rust calls the `type` field `kind` and uses snake case for the remaining fields. `form_name` is optional. Inside a form, `form_state` is scoped to that form; outside it, the snapshot holds the page state: `$` variables, unscoped fields, and each form's fields under its name. A field bound to a `$variable` appears only as that variable, and a field the user hasn't changed is left out.

```rust
for event in reply.drain_events() {
    if event.kind == "continue_conversation"
        && event.form_name.as_deref() == Some("signup")
        && event.human_friendly_message == "Sign me up"
    {
        let email = event.form_state["signup"]["email"]["value"].as_str();
        println!("Received a signup with an email: {}", email.is_some());
    }
}
```

A generated message is not proof of consent or identity. Revalidate data and enforce permissions before making a request. Drain events regularly: the queue holds at most 128 events.

## Choose an action

| Action | Result |
| --- | --- |
| `@Set($guests, $guests + 1)` | Update local state and reevaluate the view. |
| `@Reset($guests)` | Restore its declared default, or `null` if none exists. |
| `@ToAssistant(message, context)` | Queue `continue_conversation`. Optional context goes in `params.context`. |
| `@OpenUrl(url)` | Queue `open_url` with `params.url`. Only HTTP(S) URLs with a host and no credentials are accepted. The host decides whether to open them. |
| `@Run(statement)` | Request a named query or mutation through the tool queue. |

Specify an action on every button you want enabled. A single action needs no wrapper. For multiple steps use `Action([...])` and put them in execution order.

## Authorize tools explicitly

Tools start disabled. This program asks a host that provides a `save` tool to store a note. It doesn't make a network request on its own.

```text note.oui
root = Stack([field, saveBtn])
$note = ""
field = FormControl("Note", Input("note", "Write a note", "text", null, $note))
save = Mutation("save", {text: $note})
saveBtn = Button("Save", Action([@Run(save), @ToAssistant("Note saved"), @Reset($note)]))
```

1. In the host, enable only supported tools with `reply.configure_tools(["save"])`.
2. Take requests with `reply.drain_tools()`. Each `ToolCall` includes an `id`, `statement`, `tool`, `args` and `mutation` flag. Check permissions and arguments before doing work.
3. Return the outcome with `reply.complete_tool(call.id, result)`, where `result` is `Result<serde_json::Value, String>`. The session ignores stale results from replaced replies.

A mutation pauses the remaining steps until it succeeds. A failure leaves the note intact and skips the success message. A `Query` can run automatically after streaming finishes and again when its inputs change. For timed refreshes, call `reply.tick(std::time::Instant::now())` from the host's poll loop.
