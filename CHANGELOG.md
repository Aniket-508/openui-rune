# openui-rune

## 0.5.0 — 2026-12-20

### Minor changes

- [050318d](https://github.com/Aniket-508/openui-rune/commit/050318d93c5853bf7d8fbf173642f07b42c7e593) Use `RenderSession` without Rune by disabling default features, or register interactive string fields with `Library::builder()`. Batch tokens with `push_many`, inspect `try_press` outcomes and schedule refreshes with `next_wake`. Tool requests are limited to 128 active and 128 deferred.
  
  Overlapping mutations now retain their own follow-ups. Named forms emit only their own values and retry sections discard superseded defaults. Fix keyboard submission, Callout visibility, Markdown operators and negative stacked bars, and cache table cells across redraws.
  
  Rust 1.98 is now required. Custom library fingerprints include defaults instead of help text; previously saved custom replies need the original library or migration. Built-in library versions are unchanged. — Thanks @devin-ai-integration[bot]!

## 0.4.0 — 2026-12-16

### Minor changes

- [aae39da](https://github.com/Aniket-508/openui-rune/commit/aae39da51241211e209074ebf7b09c5077354bdf) The renderer now draws with a black-and-white theme modelled on shadcn/ui's neutral zinc palette, exported as `openui_rune::theme(dark)` with its colours in `openui_rune::theme::zinc`. Cards are framed with a hairline border instead of Kit's accent rule. Callouts follow shadcn's Alert, buttons and badges its variants, and charts are greyscale. Only errors are red. Tables now fill the width they are given instead of staying at their minimum width. To keep your own look, pass your Kit theme to `openui_rune::render`. — Thanks @Aniket-508!

## 0.3.0 — 2026-12-16

### Minor changes

- [454c526](https://github.com/Aniket-508/openui-rune/commit/454c52692b5602130d526116577aa55f052980db) The language runtime is now [openui-lang](https://crates.io/crates/openui-lang) from crates.io, a port of `@openuidev/lang-core`, instead of the bundled fork of openui-rs. It is re-exported as `openui_rune::openui_lang`, and `Value` is `openui_lang::Value`. `ComponentDef`, `Param` and `Type` now belong to this crate; `Param::with_default` and `Type::one_of` take JSON values. `RenderSession::runtime()` replaces `document()`, `inputs()` and `evaluation()`, `RenderSession::rendered()` replaces the `serialize` module, and `From<openui_lang::Library>` wraps a LibrarySpec read elsewhere. The `validation` module, `json_value` and `runtime_value` are gone: use `openui_lang::rules`, `Value::to_json` and `Value::from_json`. `RegistrationError::Definition` is now `RegistrationError::Name`.
  
  The crate is now licensed under MIT.
  
  Validation messages and the `url` rule follow lang-core. A query fetches again when its tool or arguments change. Outside a form, an event's `formState` is the page state: a bound field appears only as its `$variable`, and fields the user has not changed are left out. — Thanks @Aniket-508!

### Patch changes

- [ec2bcb6](https://github.com/Aniket-508/openui-rune/commit/ec2bcb6292074d9d6228f224a910147aa29d1358) Tabs size to their labels and scroll when they overflow, instead of truncating every label into a fixed width. A `RadioGroup` inside a `FormControl` shows its label once. — Thanks @Aniket-508!

## 0.2.0 — 2026-12-16

### Minor changes

- [c326da0](https://github.com/Aniket-508/openui-rune/commit/c326da0c88c9839d029f096c4e88b816788d5093) Render answers written for the official OpenUI system prompt. The catalog now has 42 components with the same names and argument order as the official React library, including `CardHeader`, `Callout`, `MarkDownRenderer`, `CodeBlock`, `LineChart`, `PieChart`, `Accordion`, `Steps`, `FollowUpBlock`, `TextArea`, `CheckBoxGroup`, `RadioGroup` and `SwitchGroup`. The runtime implements OpenUI Lang 1.1 and still passes all 59 official 1.0 conformance fixtures. Inputs keep focus, typed text and tab selection while a reply streams.
  
  Breaking: `Button` takes `"normal"` or `"destructive"` as its fourth argument, and a primary button in a form validates before running its action. `BarChart` variants are `"grouped"` and `"stacked"`; use `HorizontalBarChart` for horizontal bars. `RenderSession::new` takes a `Library`, and the `catalog` module is private: use `Library::default().spec()` to export the LibrarySpec. — Thanks @Aniket-508!

## 0.1.0

### Minor Changes

- Render complete or streaming OpenUI Lang responses in a Rune app with `Renderer`. Use 16 built-in components, register custom native views, export their ordered model schema, and receive validated form submissions as host events.
  
  Install from Git, not crates.io. The [quickstart](https://openui-rune.vercel.app/quickstart) includes the required Rune workspace patches and a standalone application.
