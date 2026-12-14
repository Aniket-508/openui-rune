---
title: Quickstart
description: Try the renderer in your browser or run the native chat on your desktop. Neither demo needs an API key.
sidebar:
  icon: terminal
---

## In your browser

Open the <a href="/playground/" data-astro-reload>playground</a> to run Rune through WebAssembly. Try the [ticket counter](/) or paste this program to bind a text field to a greeting:

```text greeting.oui
root = Stack([field, greeting])
$name = ""
field = FormControl("Name", editor)
editor = Input("name", "Type your name", "text", null, $name)
greeting = TextContent($name == "" ? "Hello!" : "Hello, " + $name + "!")
```

Type **Ada** and the last line should read **Hello, Ada!** The `null` skips the optional validation rules so `$name` lands in the fifth argument of `Input`.

## On your desktop

Install [Rust with rustup](https://rustup.rs/) and [Git](https://git-scm.com/downloads). The repository selects stable Rust. Clone it, then run the chat example:

```sh
git clone https://github.com/Aniket-508/openui-rune.git
cd openui-rune
cargo run --locked --example chat
```

The first build downloads dependencies. The desktop app runs without a browser or JavaScript runtime. It matches prompts to three bundled programs and streams them one line at a time. After the build, you can use the examples offline.

| Choose | Try this | What to look for |
| --- | --- | --- |
| <a href="/playground/#insights" data-astro-reload>Orders</a> | Pick **East coast**, then **Table**. | The total changes from 421 to 245. The chart and table share the same data. |
| <a href="/playground/#signup" data-astro-reload>Sign up</a> | Submit empty, then enter a name and an email. | Validation blocks the first submit. The second produces a local event. |
| <a href="/playground/#tickets" data-astro-reload>Tickets</a> | Add two guests, then confirm. | The total reaches \$96. The source still says `$guests = 2`, but the current value is `4`. |

## Open a file directly

Save the greeting above as `greeting.oui` in the repository root, or choose **Copy source** in the chat and save the clipboard contents there. Save only the program, without the Markdown fences.

```sh
OPENUI_FILE=greeting.oui cargo run --locked --example renderer
```

The standalone renderer reads the file when it starts. Close and rerun it after changing the file. Omit `OPENUI_FILE` to open the built-in sign-up form. To add the same view to an app, [embed a response](/embedding).
