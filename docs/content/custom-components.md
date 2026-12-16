---
title: Custom components
description: Let a model call a native Rune view by name. One definition sets the argument order in the parser and the schema in the prompt.
sidebar:
  icon: puzzle
---

## Register a view

Start with the [quickstart](/quickstart) and replace `init` with this function. The model can now call `Badge("Ready")`. The text and style come from your Rust code, not from model-generated HTML.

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

Press **Start**. The button changes `$status`, Rune evaluates the new property and the badge changes from **Build: Ready** to **Build: Running**. No model call is needed. The public playground only has the built-in catalog; run this example in the app where you registered `Badge`.

## Define the contract

- Use a unique uppercase component name. Define required parameters before optional ones. Their order determines what `Badge("Ready", "Deploy")` means.
- Choose strings, numbers, booleans, string enums, lists, objects or unions of supported data types. Use `props.get("count").and_then(|v| v.as_f64())` for a number. `props.string` yields an empty string for missing or non-string data. Handle incomplete values while streaming.
- These are **leaf views**: place them in `Stack`, `Card` or `TabItem` content. Custom child slots, action parameters and two-way bindings are not supported. Use built-in buttons and inputs to change the state read by a custom view.
- The draw function receives borrowed props and a Kit theme. It can capture shared `Send + Sync + 'static` data. Use `props.key()` to scope descendant keys when the same component appears twice.
- `register` returns a `RegistrationError` for conflicting definitions or unsupported schemas. Failed registration leaves the previous library intact. Clone the finished library to create multiple independent renderers.

## Give the model the same schema

Before moving the library into `Renderer::new`, export `library.spec()`. The value is an ordered JSON LibrarySpec. For example, write it from a build utility using `std::fs::write("library.json", library.spec().to_string())?`. Pass the resulting object to `generateSystemPrompt` from `@openuidev/lang-core` on the server. Do not alphabetize properties or use the built-in catalog export for an extended library.

The schema includes the custom signature and the content slots that accept it. Saved responses carry a schema version; changing a definition can make old replies incompatible. Keep the original library when restoring those replies.

See the [complete starter](https://github.com/Aniket-508/openui-rune/tree/v0.2.0/starter) for the button-to-host event path, or the [prompt generator](/streaming#generate-a-matching-system-prompt) for a server example.
