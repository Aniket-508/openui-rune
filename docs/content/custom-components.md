---
title: Custom components
description: Register a native Rune view the model can call by name, and give the model its schema.
sidebar:
  icon: puzzle
---

## Register a view

Replace `init` in the [quickstart](/quickstart) with this:

```rust
fn init() -> Renderer {
    use openui_rune::{ComponentDef, Library, Param, Type};
    let mut library = Library::default();
    library.register(
        ComponentDef::new("Badge", "Show a build status")
            .param(Param::required("label", Type::String))
            .param(Param::optional("prefix", Type::String).with_default("Build")),
        |props, kit| {
            let label = format!("{}: {}", props.string("prefix"), props.string("label"));
            rune::text(label).font(kit.ty.ui).color(kit.c.text_base)
        },
    ).expect("valid Badge schema");

    let mut ui = Renderer::new(library);
    ui.set_source(r#"root = Stack([status, start])
$status = "Ready"
status = Badge($status)
start = Button("Start", @Set($status, "Running"))"#);
    ui
}
```

Press **Start** and the badge changes from **Build: Ready** to **Build: Running**. The model only names `Badge` and its arguments; your Rust code draws it. The playground can't run this, since it has only the built-in components.

## Rules

- Names start with an uppercase letter and can't reuse a built-in or registered name.
- Arguments are positional, in the order you add them, and required ones come first. `Badge("Ready", "Deploy")` sets `label`, then `prefix`.
- `register` takes plain data: strings, numbers, booleans, string enums, lists, objects, or unions of these. For bindings and actions, use `register_field` below.
- Custom views are leaves inside `Stack`, `Card` or `TabItem`. Built-in buttons and inputs can change the state they read.
- A bad definition makes `register` return a `RegistrationError` and leaves the library unchanged.

`props.string(name)` gives `""` for missing or non-string values. For other types, match on `props.get(name)`, such as `Some(openui_rune::Value::Num(n))`. It returns `None` while an argument is still streaming in. Key child elements with `props.key()`, since a component can appear more than once. Clone the library to share it between renderers.

## Batch registration and interactive fields

Use `Library::builder()` for several components and call `build()` once to compile their shared parser. For a leaf that can fail, `register_fallible` accepts a callback returning `Result<El, E>` and displays a fallback on `Err`. Unlike catching a panic, this works on panic-abort builds too.

`register_field` adds a string control with positional arguments `name, value?, rules?, action?`. The value can bind to a variable. Use it directly or inside `FormControl`, where validation errors appear with the label.

```rust
use openui_rune::{Library, Renderer, kit, rune};

let mut builder = Library::builder();
builder.register_field("DayPicker", "Pick a day", |props, theme| {
    let (handle, value) = props.field().expect("registered field");
    kit::Button::new(if value.is_empty() { "Pick Monday" } else { value })
        .on_press(move |ui: &mut Renderer, _: &mut rune::Tx| {
            if handle.edit(ui.session_mut(), "Monday") {
                let _ = handle.press(ui.session_mut());
            }
        })
        .build(theme)
}).unwrap();
let mut ui = Renderer::new(builder.build());
ui.set_source(r#"root = Stack([day])
day = DayPicker("day", $day, {required: true}, @ToAssistant("Picked"))"#);
```

The handle identifies this occurrence in this reply. It won't edit a replacement reply. To validate or replay without native views, register the same definitions in the same order using `define` and `define_field` instead.

## Give the model the schema

`library.spec()` returns the ordered LibrarySpec JSON, your views included. The parser reads the same spec. Export it before you move the library into `Renderer::new`:

```rust
std::fs::write("library.json", library.spec().to_string())?;
```

On your server, pass it to `generateSystemPrompt` from `@openuidev/lang-core`, or use the [prompt generator](/streaming#generate-a-matching-system-prompt). Keep its property order.

Saved replies only load into a matching library version. Custom versions now include defaults and positional signatures, but not component descriptions. The fingerprint format changed: replay older custom replies with the original library, or review and re-encode them against the new schema before migrating. Built-in-only versions are unchanged. The [starter](https://github.com/Aniket-508/openui-rune/tree/v0.5.0/starter) is a complete app with a custom view and a host event.
