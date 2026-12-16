---
cargo/openui-rune: minor
---

The language runtime is now [openui-lang](https://crates.io/crates/openui-lang) from crates.io, a port of `@openuidev/lang-core`, instead of the bundled fork of openui-rs. It is re-exported as `openui_rune::openui_lang`, and `Value` is `openui_lang::Value`. `ComponentDef`, `Param` and `Type` now belong to this crate; `Param::with_default` and `Type::one_of` take JSON values. `RenderSession::runtime()` replaces `document()`, `inputs()` and `evaluation()`, `RenderSession::rendered()` replaces the `serialize` module, and `From<openui_lang::Library>` wraps a LibrarySpec read elsewhere. The `validation` module, `json_value` and `runtime_value` are gone: use `openui_lang::rules`, `Value::to_json` and `Value::from_json`. `RegistrationError::Definition` is now `RegistrationError::Name`.

The crate is now licensed under MIT.

Validation messages and the `url` rule follow lang-core. A query fetches again when its tool or arguments change. Outside a form, an event's `formState` is the page state: a bound field appears only as its `$variable`, and fields the user has not changed are left out.
