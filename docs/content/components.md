---
title: Component reference
description: The Rune catalog defines 42 components with the same names and argument order as the official OpenUI component library. Arguments are positional. Omit trailing optional arguments or pass null to skip a slot in the middle.
sidebar:
  label: Components
  icon: blocks
---

The catalog follows the official OpenUI React library (`openuiLibrary`) by name and positional signature, so programs written for the official system prompt render here unchanged. The signatures below mark optional arguments with `?`. Do not type the `?` in a program. Use `[...]` for a list, even with one item.

Item components (`TabItem`, `AccordionItem`, `StepsItem`, `SelectItem`, `CheckBoxItem`, `RadioItem`, `SwitchItem`, `ListItem`, `FollowUpItem`, `Col` and `Series`) belong inside their parent. `Tag` is a table cell, not a direct child of a container.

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

Use `Stack` for the program root. `Card` adds a frame by default; `"sunk"` draws a recessed panel and `"clear"` an unframed group.

| Argument | Default | Other values |
| --- | --- | --- |
| `direction` | `"column"` | `"row"` |
| `gap` | `"m"` (12 px) | `"none"` (0), `"xs"` (4), `"s"` (6), `"l"` (20), `"xl"` (28), `"2xl"` (40) |
| `align` | `"stretch"` | `"start"`, `"center"`, `"end"`, `"baseline"` |
| `justify` | `"start"` | `"center"`, `"end"`, `"between"`, `"around"`, `"evenly"` |
| `wrap` | `false` | `true` (with `"between"`, wrapped rows stay start-aligned) |

`Tabs` and `Accordion` take items with a stable unique value, a short trigger label and a list of content. The first tab starts selected and the first accordion section starts open. Both keep the user's choice while a response streams. `Steps` numbers each `StepsItem`. `Separator` draws a horizontal or vertical rule.

## Content

```text
CardHeader(title?, subtitle?)
TextContent(text, size?)
MarkDownRenderer(textMarkdown, variant?)
Callout(variant, title, description, visible?)
Image(alt, src?)
CodeBlock(language, codeString)
```

- `TextContent` displays plain text. Sizes are `"default"`, `"small"`, `"large"`, `"small-heavy"` and `"large-heavy"`.
- `MarkDownRenderer` draws headings, paragraphs, lists, block quotes, fenced code, rules, **bold**, *italic*, `code` and links. Its variant is `"clear"` (default), `"card"` or `"sunk"`.
- `Callout` variants are `"info"`, `"warning"`, `"error"`, `"success"` and `"neutral"`. Bind `visible` to a boolean (`$saved`) to show it conditionally; the user can dismiss a bound callout, which sets the variable to `false`.
- `Image` takes the alt text first. Rune has no network image loader, so the renderer shows a framed placeholder with the alt text and the URL.
- `CodeBlock` shows the code in a monospaced block with its language label.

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

`Table` takes a list of `Col` entries with one cell per row in row order. A column holds strings and numbers, or components such as `Tag` and `Button` from `@Each`. `"number"` aligns values to the end of the column and `"action"` marks a column of buttons.

```text tasks.oui
root = Stack([table])
rows = [{name: "Docs", status: "open"}, {name: "Charts", status: "done"}]
table = Table([Col("Task", rows.name), Col("Status", @Each(rows, "r", Tag(r.status, null, "sm", r.status == "done" ? "success" : "warning")))])
```

`Tag` variants are `"neutral"`, `"info"`, `"success"`, `"warning"` and `"danger"`. `TagBlock` shows a row of plain tags from a list of strings.

`ListBlock` numbers its items by default; `"image"` shows a thumbnail placeholder instead. A `ListItem` with an action becomes pressable and shows its `actionLabel`. `FollowUpBlock` lists suggestions at the end of a reply: pressing a `FollowUpItem` sends its text as a user message (a `continue_conversation` event, the same as `@ToAssistant`).

## Charts

```text
BarChart(labels, series, variant?, xLabel?, yLabel?, height?, stackGroups?)
LineChart(labels, series, variant?, xLabel?, yLabel?, height?)
HorizontalBarChart(labels, series, variant?, xLabel?, yLabel?)
Series(category, values)
PieChart(labels, values, variant?, appearance?)
```

Each `Series` pairs one number with each label; `null` leaves a gap. Keep the lengths equal and use at most 512 labels, or the chart is hidden with a diagnostic. `"grouped"` bar charts draw one plot per series. `"stacked"` stacks every series in one bar per label, and `stackGroups` (`{"Series name": "stack id"}`) stacks only series that share an id. A supplied height is clamped to 80–800 pixels.

`LineChart` accepts `"linear"`, `"natural"` and `"step"`; every variant is drawn with straight segments. `PieChart` takes plain arrays of labels and non-negative numbers. Its variant is `"pie"` or `"donut"`, and its appearance `"circular"` or `"semiCircular"`.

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

<a href="/playground/#insights" data-astro-reload>Try the chart with a region filter</a> or read the [complete program on GitHub](https://github.com/Aniket-508/openui-rune/blob/main/examples/insights.oui).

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

- `Form` takes one `Buttons` group and a list of `FormControl` fields, empty by default. Use distinct form names and distinct field names within each form.
- `FormControl` labels one `Input`, `TextArea`, `Select`, `CheckBoxGroup` or `RadioGroup` and can display a short hint.
- `Input` types are `"text"` (default), `"email"`, `"password"`, `"number"` and `"url"`. `TextArea` shows `rows` lines, three by default.
- `Select` and `RadioGroup` store the chosen item's **value**, not its label. `RadioGroup` starts at `defaultValue`.
- `CheckBoxGroup` and `SwitchGroup` store an object mapping each item's `name` to `true` or `false`, starting from `defaultChecked`. A group with no checked item counts as empty for `required`. `SwitchGroup` is a standalone settings group; its variant is `"clear"`, `"card"` or `"sunk"`.
- Bind `value` to a variable (`$plan`) to read and write a field from the program. Unbound fields keep what the user entered while the response streams and when a later edit replaces the program. All fields accept [validation rules](/actions).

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

`Buttons` lays out a list of buttons in a wrapping `"row"` by default. Choose `"column"` for long labels. A `Button` can also appear on its own or in a table column.

| Argument | Behavior |
| --- | --- |
| `action` | A single action or `Action([...])`. Without one, the button is disabled. |
| `variant` | `"primary"` by default, `"secondary"` for an outline, or `"tertiary"` for a borderless button. |
| `type` | `"normal"` by default, or `"destructive"` for a danger button. |
| `size` | `"medium"` by default, or `"extra-small"`, `"small"` or `"large"`. |

Inside a form, a primary button validates the form's fields first when its action sends a message (`@ToAssistant`), runs a mutation or calls a custom action, as the official renderer does. Secondary and tertiary buttons never validate, so use them for cancel or skip. Pressing Return in an input presses the form's first validating button.

See the [ticket counter](/) for a local `@Set` action and [actions and forms](/actions) for host events.

## Limits

A reply mounts at most 4096 components. Components past the limit are hidden and reported with a `limit-exceeded` diagnostic; the rest of the reply stays interactive.

The official library also defines components this catalog does not render yet: `TextCallout`, `ImageBlock`, `ImageGallery`, `InlineHeader`, `EditableTable`, `AreaChart`, `RadarChart`, `RadialChart`, `SingleStackedBarChart`, `Slice`, `ScatterChart`, `ScatterSeries`, `Point`, `Label`, `DatePicker`, `Slider`, `Chips`, `ChipItem`, `OptionCards`, `OptionCard`, `IconButton`, `Icon`, `EntityList`, `Carousel`, `Modal`, and the card-block family. A program that uses them gets a diagnostic for each unknown component.

## Export the catalog

The [Rust definitions](https://github.com/Aniket-508/openui-rune/blob/main/src/catalog.rs) drive both parsing and the generated library specification. From the repository root, print that specification as JSON:

```sh
cargo run --locked --quiet --example spec
```

Use `components` for the signatures and `schema` for accepted types. Keep property order intact when building a [system prompt](/streaming).
