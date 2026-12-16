---
title: Component reference
description: The 42 built-in components, with the same names and argument order as the official OpenUI library.
sidebar:
  label: Components
  icon: blocks
---

Names and argument order match the official React library (`openuiLibrary`), so programs written for its system prompt render unchanged. Arguments are positional. `?` marks an optional one: leave trailing ones out, or pass `null` to skip one. Lists always use `[...]`.

Item components (`TabItem`, `AccordionItem`, `StepsItem`, `SelectItem`, `CheckBoxItem`, `RadioItem`, `SwitchItem`, `ListItem`, `FollowUpItem`, `Col`, `Series`) only go inside their parent. `Tag` only goes in a table cell.

## Layout

```text
Stack(children, direction?, gap?, align?, justify?, wrap?)
Card(children, variant?, direction?, gap?, align?, justify?, wrap?)
Tabs(items)
TabItem(value, trigger, content)
Accordion(items)
AccordionItem(value, trigger, content)
Steps(items)
StepsItem(title, details)
Separator(orientation?, decorative?)
```

The root is a `Stack`. `Card` variants are `"card"` (framed, default), `"sunk"` and `"clear"`.

| Argument | Default | Other values |
| --- | --- | --- |
| `direction` | `"column"` | `"row"` |
| `gap` | `"m"` (12 px) | `"none"` (0), `"xs"` (4), `"s"` (6), `"l"` (20), `"xl"` (28), `"2xl"` (40) |
| `align` | `"stretch"` | `"start"`, `"center"`, `"end"`, `"baseline"` |
| `justify` | `"start"` | `"center"`, `"end"`, `"between"`, `"around"`, `"evenly"` |
| `wrap` | `false` | `true` (with `"between"`, wrapped rows stay start-aligned) |

Tab and accordion items need a unique `value` and a short `trigger` label. The first tab and first section start open, and the user's choice survives streaming. `Separator` is `"horizontal"` or `"vertical"`.

## Content

```text
CardHeader(title?, subtitle?)
TextContent(text, size?)
MarkDownRenderer(textMarkdown, variant?)
Callout(variant, title, description, visible?)
Image(alt, src?)
CodeBlock(language, codeString)
```

- `TextContent` sizes: `"default"`, `"small"`, `"large"`, `"small-heavy"`, `"large-heavy"`.
- `MarkDownRenderer` covers headings, lists, quotes, code, rules, emphasis and links. Variants: `"clear"` (default), `"card"`, `"sunk"`.
- `Callout` variants: `"info"`, `"warning"`, `"error"`, `"success"`, `"neutral"`. Bind `visible` to a `$boolean` to make it dismissible.
- `Image` shows a placeholder with the alt text and URL. Rune can't load images from URLs.

## Data display

```text
Table(columns)
Col(label, data, type?)
TagBlock(tags, size?)
Tag(text, icon?, size?, variant?)
ListBlock(items, variant?, size?)
ListItem(title, subtitle?, image?, actionLabel?, action?)
FollowUpBlock(items)
FollowUpItem(text)
```

A `Col` holds one cell per row: values, or components such as `Tag` and `Button` from `@Each`. Type `"number"` aligns values to the end; `"action"` marks a button column.

```text tasks.oui
root = Stack([table])
rows = [{name: "Docs", status: "open"}, {name: "Charts", status: "done"}]
table = Table([Col("Task", rows.name), Col("Status", @Each(rows, "r", Tag(r.status, null, "sm", r.status == "done" ? "success" : "warning")))])
```

- `Tag` variants: `"neutral"`, `"info"`, `"success"`, `"warning"`, `"danger"`. Tag sizes: `"sm"`, `"md"` (default), `"lg"`.
- `ListBlock` variants: `"number"` (default) or `"image"`. Sizes: `"default"`, `"small"`. A `ListItem` with an action is pressable; its `image` is `{src, alt}`.
- Pressing a `FollowUpItem` sends its text as a `continue_conversation` event.

## Charts

```text
BarChart(labels, series, variant?, xLabel?, yLabel?, height?, stackGroups?)
LineChart(labels, series, variant?, xLabel?, yLabel?, height?)
HorizontalBarChart(labels, series, variant?, xLabel?, yLabel?)
Series(category, values)
PieChart(labels, values, variant?, appearance?)
```

Each `Series` needs one number per label; `null` leaves a gap. Mismatched lengths or more than 512 labels hide the chart with a diagnostic. Height is clamped to 80–800 px.

- Bar variants: `"grouped"` (default) draws one plot per series, `"stacked"` stacks them. `stackGroups` (`{"Series name": "stack id"}`) stacks only series with the same id.
- `LineChart` takes `"linear"`, `"natural"` or `"step"`, but draws straight segments for all three.
- `PieChart` takes non-negative values. Variants: `"pie"`, `"donut"`. Appearance: `"circular"`, `"semiCircular"`.

```text orders.oui
root = Stack([summary, views])
days = ["Mon", "Tue", "Wed", "Thu", "Fri"]
orders = [38, 32, 54, 51, 70]
summary = TextContent("Orders: " + @Sum(orders), "large-heavy")
views = Tabs([plotTab, dataTab])
plotTab = TabItem("chart", "Chart", [chart])
dataTab = TabItem("table", "Table", [table])
chart = BarChart(days, [Series("Orders", orders)], "grouped", "Day of week", null, 165)
table = Table([Col("Day", days), Col("Orders", orders, "number")])
```

<a href="/playground/#insights" data-astro-reload>Try a chart with a filter</a> or read the [full program](https://github.com/Aniket-508/openui-rune/blob/main/examples/insights.oui).

## Forms and fields

```text
Form(name, buttons, fields?)
FormControl(label, input, hint?)
Input(name, placeholder?, type?, rules?, value?)
TextArea(name, placeholder?, rows?, rules?, value?)
Select(name, items, placeholder?, rules?, value?, size?)
SelectItem(value, label)
CheckBoxGroup(name, items, rules?, value?)
CheckBoxItem(label, description, name, defaultChecked?)
RadioGroup(name, items, defaultValue?, rules?, value?)
RadioItem(label, description, value)
SwitchGroup(name, items, variant?, value?)
SwitchItem(label?, description?, name, defaultChecked?)
```

- `Form` takes one `Buttons` group and a list of `FormControl`s. `FormControl` wraps an `Input`, `TextArea`, `Select`, `CheckBoxGroup` or `RadioGroup`.
- `Input` types: `"text"`, `"email"`, `"password"`, `"number"`, `"url"`. `TextArea` shows three rows by default. `Select` sizes: `"small"`, `"medium"` (default), `"large"`.
- `Select` and `RadioGroup` store the item's value, not its label.
- `CheckBoxGroup` and `SwitchGroup` store `{name: true | false}` per item. `SwitchGroup` stands alone; variants `"clear"`, `"card"`, `"sunk"`.
- Bind `value` to a `$variable` to read or set it from the program. Unbound fields keep user input while the reply streams or gets edited.
- The `rules` object is covered in [actions and forms](/actions).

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

`Buttons` is a wrapping row by default; use `"column"` for long labels.

| Argument | Values |
| --- | --- |
| `action` | One action or `Action([...])`. Without one, the button is disabled. |
| `variant` | `"primary"` (default), `"secondary"`, `"tertiary"` |
| `type` | `"normal"` (default), `"destructive"` |
| `size` | `"extra-small"`, `"small"`, `"medium"` (default), `"large"` |

Only primary buttons validate a form. Return in an input presses the form's first validating button. See [actions and forms](/actions) for details, and the [ticket counter](/) for `@Set`.

## Limits

A reply mounts at most 4096 components. The rest are hidden with a `limit-exceeded` diagnostic.

Not rendered yet: `TextCallout`, `ImageBlock`, `ImageGallery`, `InlineHeader`, `EditableTable`, `AreaChart`, `RadarChart`, `RadialChart`, `SingleStackedBarChart`, `Slice`, `ScatterChart`, `ScatterSeries`, `Point`, `Label`, `DatePicker`, `Slider`, `Chips`, `ChipItem`, `OptionCards`, `OptionCard`, `IconButton`, `Icon`, `EntityList`, `Carousel`, `Modal`, and the card-block family. Each use gets an `unknown-component` diagnostic.

## Export the catalog

The [catalog source](https://github.com/Aniket-508/openui-rune/blob/main/src/catalog.rs) builds both the parser and the library spec. Print the spec from the repo root:

```sh
cargo run --locked --quiet --example spec
```

`components` has the signatures and `schema` the types. Keep property order when you build a [system prompt](/streaming): it defines argument order.
