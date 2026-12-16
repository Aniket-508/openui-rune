# openui-rune

## 0.2.0 — 2026-12-16

### Minor changes

- [c326da0](https://github.com/Aniket-508/openui-rune/commit/c326da0c88c9839d029f096c4e88b816788d5093) Render answers written for the official OpenUI system prompt. The catalog now has 42 components with the same names and argument order as the official React library, including `CardHeader`, `Callout`, `MarkDownRenderer`, `CodeBlock`, `LineChart`, `PieChart`, `Accordion`, `Steps`, `FollowUpBlock`, `TextArea`, `CheckBoxGroup`, `RadioGroup` and `SwitchGroup`. The runtime implements OpenUI Lang 1.1 and still passes all 59 official 1.0 conformance fixtures. Inputs keep focus, typed text and tab selection while a reply streams.
  
  Breaking: `Button` takes `"normal"` or `"destructive"` as its fourth argument, and a primary button in a form validates before running its action. `BarChart` variants are `"grouped"` and `"stacked"`; use `HorizontalBarChart` for horizontal bars. `RenderSession::new` takes a `Library`, and the `catalog` module is private: use `Library::default().spec()` to export the LibrarySpec. — Thanks @Aniket-508!

## 0.1.0

### Minor Changes

- Render complete or streaming OpenUI Lang responses in a Rune app with `Renderer`. Use 16 built-in components, register custom native views, export their ordered model schema, and receive validated form submissions as host events.
  
  Install from Git, not crates.io. The [quickstart](https://openui-rune.vercel.app/quickstart) includes the required Rune workspace patches and a standalone application.
