---
title: Component reference
description: The Rune catalog defines 16 components. Arguments are positional. Omit trailing optional arguments or pass null to skip a slot in the middle.
sidebar:
  label: Components
  icon: blocks
---

The signatures below mark optional arguments with `?`. Do not type the `?` in a program. Use `[...]` for a list, even with one item. `SelectItem`, `TabItem`, `Col` and `Series` belong inside their respective parent components, not directly inside a `Stack`.

## Layout and text

```text
Stack(children, direction?, gap?, align?, justify?, wrap?)
Card(children, variant?, direction?, gap?, align?, justify?, wrap?)
TextContent(text, size?)
```

Use `Stack` for the program root. Both containers accept a list of children. `Card` adds a frame by default; pass `"clear"` instead of `"card"` for an unframed group.

| Argument | Default | Other values |
| --- | --- | --- |
| `direction` | `"column"` | `"row"` |
| `gap` | `"m"` (12 px) | `"none"` (0), `"s"` (6), `"l"` (20) |
| `align` | `"stretch"` | `"start"`, `"center"`, `"end"` |
| `justify` | `"start"` | `"center"`, `"end"`, `"between"` |
| `wrap` | `false` | `true` |

`TextContent` displays plain text, not markup. Sizes are `"default"`, `"small"`, `"large"`, `"small-heavy"` and `"large-heavy"`.

```text schedule.oui
root = Stack([pass])
pass = Card([title, detail], "card", "column", "s")
title = TextContent("Demo night", "large-heavy")
detail = TextContent("Friday at 6 pm / Main stage", "small")
```

## Forms and fields

```text
Form(name, buttons, fields?)
FormControl(label, input, hint?)
Input(name, placeholder?, type?, rules?, value?)
Select(name, items, placeholder?, rules?, value?, size?)
SelectItem(value, label)
```

- `Form` takes one `Buttons` group and a list of `FormControl` fields, empty by default. Use distinct form names and distinct field names within each form.
- `FormControl` labels a single `Input` or `Select` and can display a short hint.
- `Input` is single-line. Its type defaults to `"text"`; `"email"` changes the input mode. Both fields accept [validation rules](/actions).
- `Select` takes a list of `SelectItem` entries. Bind the fifth argument to a string variable to read and write the selected **value**, not the label. Its size defaults to `"medium"`; `"small"` and `"large"` are also valid.

```text region.oui
root = Stack([field, summary])
$region = "all"
field = FormControl("Region", picker)
picker = Select("region", [all, east], "Choose a region", null, $region)
all = SelectItem("all", "All stores")
east = SelectItem("east", "East coast")
summary = TextContent("Selected value: " + $region)
```

## Buttons

```text
Buttons(buttons, direction?)
Button(label, action?, variant?, type?, size?)
```

`Buttons` lays out a list of buttons in a wrapping `"row"` by default. Choose `"column"` for long labels. A `Button` can also appear on its own.

| Argument | Behavior |
| --- | --- |
| `action` | A single action or `Action([...])`. Without one, the button is disabled. |
| `variant` | `"primary"` by default, or `"secondary"` for an outline. |
| `type` | `"submit"` validates a form. `"button"` skips validation. Only the first button in a form defaults to submit. |
| `size` | `"medium"` by default, or `"small"` or `"large"`. |

See the [ticket counter](/) for a local `@Set` action and [actions and forms](/actions) for host events.

## Tabs, tables and charts

```text
Tabs(items)
TabItem(value, trigger, content)
Table(columns)
Col(label, data, type?)
BarChart(labels, series, variant?, xLabel?, yLabel?, height?)
Series(category, values)
```

`Tabs` takes a list of `TabItem` entries. Give each a stable unique value, a short trigger label and a list of content. The first tab starts selected.

`Table` takes a list of `Col` entries. Supply equal-length lists of strings or numbers in row order. `"number"` aligns values to the end of the column. Use `"string"` or omit the type for text.

`BarChart` pairs each string label with a finite number in each `Series`. Keep the lengths equal; unmatched entries are dropped. Multiple series draw separate plots. The default orientation is `"vertical"`; `"horizontal"` rotates the bars. A supplied height is clamped to 80–800 pixels.

```text orders.oui
root = Stack([summary, views])
days = ["Mon", "Tue", "Wed", "Thu", "Fri"]
orders = [38, 32, 54, 51, 70]
summary = TextContent("Orders: " + @Sum(orders), "large-heavy")
views = Tabs([plotTab, dataTab])
plotTab = TabItem("chart", "Chart", [chart])
dataTab = TabItem("table", "Table", [table])
chart = BarChart(days, [Series("Orders", orders)], "vertical", "Day of week", null, 165)
table = Table([Col("Day", days), Col("Orders", orders, "number")])
```

<a href="/playground/#insights" data-astro-reload>Try the chart with a region filter</a> or read the [complete program on GitHub](https://github.com/Aniket-508/openui-rune/blob/main/examples/insights.oui).

## Export the catalog

The [Rust definitions](https://github.com/Aniket-508/openui-rune/blob/main/src/catalog.rs) drive both parsing and the generated library specification. From the repository root, print that specification as JSON:

```sh
cargo run --locked --quiet --example spec
```

Use `components` for the signatures and `schema` for accepted types. Keep property order intact when building a [system prompt](/streaming).
