---
cargo/openui-rune: minor
---

Render answers written for the official OpenUI system prompt. The catalog now has 42 components with the same names and argument order as the official React library, including `CardHeader`, `Callout`, `MarkDownRenderer`, `CodeBlock`, `LineChart`, `PieChart`, `Accordion`, `Steps`, `FollowUpBlock`, `TextArea`, `CheckBoxGroup`, `RadioGroup` and `SwitchGroup`. The runtime implements OpenUI Lang 1.1 and still passes all 59 official 1.0 conformance fixtures. Inputs keep focus, typed text and tab selection while a reply streams.

Breaking: `Button` takes `"normal"` or `"destructive"` as its fourth argument, and a primary button in a form validates before running its action. `BarChart` variants are `"grouped"` and `"stacked"`; use `HorizontalBarChart` for horizontal bars. `RenderSession::new` takes a `Library`, and the `catalog` module is private: use `Library::default().spec()` to export the LibrarySpec.
