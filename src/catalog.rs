//! The Rune component ABI, matching the official `openuiLibrary` by name and
//! positional signature. Append optional parameters; never move existing slots.
//! [`export`] writes the very same definitions the parser library is built from.

use std::sync::{Arc, LazyLock};

use crate::{ComponentDef, Param, Type, component::reference};
use openui_lang::{Value, ordered::OJ};
use serde_json::{Value as Json, json};

pub const ID: &str = "openui-rune";
pub const VERSION: &str = "1.0.0";

// A new entry must have both a definition below and a native dispatch arm.
macro_rules! kinds {
    ($($kind:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
        pub enum Kind { $($kind),+ }

        impl Kind {
            pub const ALL: &'static [Self] = &[$(Self::$kind),+];

            pub const fn name(self) -> &'static str {
                match self { $(Self::$kind => stringify!($kind)),+ }
            }

            pub fn from_name(name: &str) -> Option<Self> {
                match name {
                    $(stringify!($kind) => Some(Self::$kind),)+
                    _ => None,
                }
            }
        }
    };
}

kinds! {
    // Layout
    Stack, Card, Tabs, TabItem, Accordion, AccordionItem, Steps, StepsItem, Separator,
    // Content
    CardHeader, TextContent, MarkDownRenderer, Callout, Image, CodeBlock,
    // Tables and data display
    Table, Col, TagBlock, Tag, ListBlock, ListItem, FollowUpBlock, FollowUpItem,
    // Charts
    BarChart, LineChart, HorizontalBarChart, Series, PieChart,
    // Forms
    Form, FormControl, Input, TextArea, Select, SelectItem, CheckBoxGroup, CheckBoxItem,
    RadioGroup, RadioItem, SwitchGroup, SwitchItem,
    // Buttons
    Buttons, Button,
}

/// The built-in catalog: its exported LibrarySpec and the parser library read from it.
pub(crate) static CATALOG: LazyLock<(Json, Arc<openui_lang::Library>)> = LazyLock::new(|| {
    let spec = export(&build(&[]), ID, VERSION);
    let parser = Arc::new(parser(&spec));
    (spec, parser)
});

/// The built-in definitions followed by `custom`, whose names join the content slots.
pub(crate) fn build(custom: &[ComponentDef]) -> Vec<ComponentDef> {
    Kind::ALL
        .iter()
        .map(|kind| kind.definition(custom))
        .chain(custom.iter().cloned())
        .collect()
}

/// The parser library for a LibrarySpec, its keys read in positional order.
pub(crate) fn parser(spec: &Json) -> openui_lang::Library {
    openui_lang::Library::from_ordered(&OJ::from_json(spec))
}

fn slot<const N: usize>(kinds: [Kind; N]) -> Type {
    Type::components(kinds.map(Kind::name))
}

// Upstream `ContentChildUnion` plus the chat-only ListBlock and FollowUpBlock,
// layout containers, and the standalone controls this catalog has always accepted.
// Tag is a Col cell, never a direct child.
fn content(custom: &[ComponentDef]) -> Type {
    use Kind::*;
    let builtins = [
        Stack,
        Card,
        CardHeader,
        TextContent,
        MarkDownRenderer,
        Callout,
        Image,
        CodeBlock,
        Separator,
        Tabs,
        Accordion,
        Steps,
        Table,
        TagBlock,
        ListBlock,
        FollowUpBlock,
        BarChart,
        LineChart,
        HorizontalBarChart,
        PieChart,
        Form,
        FormControl,
        Input,
        TextArea,
        Select,
        CheckBoxGroup,
        RadioGroup,
        SwitchGroup,
        Buttons,
        Button,
    ];
    Type::list(Type::components(
        builtins
            .into_iter()
            .map(|kind| kind.name().to_owned())
            .chain(custom.iter().map(|def| def.name().to_owned())),
    ))
}

/// An optional enum in upstream order with an explicit rendering default.
fn choice<const N: usize>(name: &str, choices: [&str; N], default: &str) -> Param {
    debug_assert!(choices.contains(&default));
    Param::optional(name, Type::one_of(choices)).with_default(default)
}

fn size() -> Param {
    choice("size", ["small", "medium", "large"], "medium")
}

pub(crate) fn rules() -> Param {
    use Type::{Boolean, Number, String};
    Param::optional(
        "rules",
        Type::object([
            Param::optional("required", Boolean),
            Param::optional("email", Boolean),
            Param::optional("url", Boolean),
            Param::optional("numeric", Boolean),
            Param::optional("min", Number),
            Param::optional("max", Number),
            Param::optional("minLength", Number),
            Param::optional("maxLength", Number),
            Param::optional("pattern", String),
        ]),
    )
}

// Upstream `Record<string, T>`: an object whose keys are unchecked.
fn record() -> Type {
    Type::object([])
}

impl Kind {
    fn definition(self, custom: &[ComponentDef]) -> ComponentDef {
        use Kind::*;
        use Type::{Boolean, Number, String};
        let component = |description| ComponentDef::new(self.name(), description);
        let text = || Param::optional("value", String).bindable();
        let flex = |def: ComponentDef| {
            def.param(choice("direction", ["row", "column"], "column"))
                .param(choice(
                    "gap",
                    ["none", "xs", "s", "m", "l", "xl", "2xl"],
                    "m",
                ))
                .param(choice(
                    "align",
                    ["start", "center", "end", "stretch", "baseline"],
                    "stretch",
                ))
                .param(choice(
                    "justify",
                    ["start", "center", "end", "between", "around", "evenly"],
                    "start",
                ))
                .param(Param::optional("wrap", Boolean).with_default(false))
        };
        let series = || Param::required("series", Type::list(slot([Series])));
        let axes = |def: ComponentDef| {
            def.param(Param::optional("xLabel", String))
                .param(Param::optional("yLabel", String))
        };
        let disclosure = |def: ComponentDef| {
            def.param(Param::required("value", String))
                .param(Param::required("trigger", String))
                .param(Param::required("content", content(custom)))
        };
        match self {
            Stack => flex(
                component("Page root or nested flex layout. Defaults to a column; use row with wrap for grids.")
                    .param(Param::required("children", content(custom))),
            ),
            Card => flex(
                component("Group related content. card is framed, sunk is recessed, clear is unframed. Cards share space in rows.")
                    .param(Param::required("children", content(custom)))
                    .param(choice("variant", ["card", "sunk", "clear"], "card")),
            ),
            Tabs => component("Alternate views of related content. Put the initial tab first.")
                .param(Param::required("items", Type::list(slot([TabItem])))),
            TabItem => disclosure(component("Inside Tabs only. value is a stable unique id, trigger is the tab label.")),
            Accordion => component("Collapsible sections. The first section starts open.")
                .param(Param::required("items", Type::list(slot([AccordionItem])))),
            AccordionItem => disclosure(component("Inside Accordion only. value is a unique id, trigger is the section title.")),
            Steps => component("Step-by-step guide.")
                .param(Param::required("items", Type::list(slot([StepsItem])))),
            StepsItem => component("Inside Steps only. Title and details text for one step.")
                .param(Param::required("title", String))
                .param(Param::required("details", String)),
            Separator => component("Visual divider between content sections.")
                .param(choice("orientation", ["horizontal", "vertical"], "horizontal"))
                .param(Param::optional("decorative", Boolean)),
            CardHeader => component("Header with optional title and subtitle. Put it first in a Card.")
                .param(Param::optional("title", String))
                .param(Param::optional("subtitle", String)),
            TextContent => component("Plain text, not markup. Use large-heavy for a title.")
                .param(Param::required("text", String))
                .param(choice("size", ["small", "default", "large", "small-heavy", "large-heavy"], "default")),
            MarkDownRenderer => component("Markdown text: headings, lists, quotes, code, emphasis and links. Optional container variant.")
                .param(Param::required("textMarkdown", String))
                .param(choice("variant", ["clear", "card", "sunk"], "clear")),
            Callout => component("Callout banner. Bind visible to a $boolean to let the user dismiss it.")
                .param(Param::required("variant", Type::one_of(["info", "warning", "error", "success", "neutral"])))
                .param(Param::required("title", String))
                .param(Param::required("description", String))
                .param(Param::optional("visible", Boolean).bindable()),
            Image => component("Image with alt text and an optional URL. alt comes first.")
                .param(Param::required("alt", String))
                .param(Param::optional("src", String)),
            CodeBlock => component("Monospaced code block with a language label.")
                .param(Param::required("language", String))
                .param(Param::required("codeString", String)),
            Table => component("Compare rows of data. Columns hold one cell per row.")
                .param(Param::required("columns", Type::list(slot([Col])))),
            Col => component("Inside Table only. data is an array of values or components (Tag, Button) in row order.")
                .param(Param::required("label", String))
                .param(Param::required("data", Type::Any))
                .param(Param::optional("type", Type::one_of(["string", "number", "action"]))),
            TagBlock => component("A row of tags. tags is an array of strings.")
                .param(Param::required("tags", Type::list(String)))
                .param(choice("size", ["sm", "md", "lg"], "md")),
            Tag => component("Styled tag for Col cells. Choose a variant by value.")
                .param(Param::required("text", String))
                .param(Param::optional("icon", Type::Any))
                .param(choice("size", ["sm", "md", "lg"], "md"))
                .param(choice("variant", ["neutral", "info", "success", "warning", "danger"], "neutral")),
            ListBlock => component("Numbered or image list of ListItem references.")
                .param(Param::required("items", Type::list(slot([ListItem]))))
                .param(choice("variant", ["number", "image"], "number"))
                .param(choice("size", ["default", "small"], "default")),
            ListItem => component("Inside ListBlock only. With an action the item becomes clickable.")
                .param(Param::required("title", String))
                .param(Param::optional("subtitle", String))
                .param(Param::optional(
                    "image",
                    Type::object([Param::required("src", String), Param::required("alt", String)]),
                ))
                .param(Param::optional("actionLabel", String))
                .param(Param::optional("action", Type::action())),
            FollowUpBlock => component("Clickable follow-up suggestions at the end of a response.")
                .param(Param::required("items", Type::list(slot([FollowUpItem])))),
            FollowUpItem => component("Inside FollowUpBlock only. Clicking sends the text as a user message.")
                .param(Param::required("text", String)),
            BarChart => axes(
                component("Vertical bars comparing categories. One label per value; height is in pixels.")
                    .param(Param::required("labels", Type::list(String)))
                    .param(series())
                    .param(choice("variant", ["grouped", "stacked"], "grouped")),
            )
            .param(Param::optional("height", Number))
            .param(Param::optional("stackGroups", record())),
            LineChart => axes(
                component("Lines over categories for trends. One label per value; null leaves a gap.")
                    .param(Param::required("labels", Type::list(String)))
                    .param(series())
                    .param(choice("variant", ["linear", "natural", "step"], "linear")),
            )
            .param(Param::optional("height", Number)),
            HorizontalBarChart => axes(
                component("Horizontal bars for long category labels or ranked lists.")
                    .param(Param::required("labels", Type::list(String)))
                    .param(series())
                    .param(choice("variant", ["grouped", "stacked"], "grouped")),
            ),
            Series => component("Inside a chart only. A series name and one number per label; null for a missing value.")
                .param(Param::required("category", String))
                // Null items always pass value checks, so a plain number list allows gaps.
                .param(Param::required("values", Type::list(Number))),
            PieChart => component("Circular slices from plucked arrays: one non-negative value per label.")
                .param(Param::required("labels", Type::list(String)))
                .param(Param::required("values", Type::list(Number)))
                .param(choice("variant", ["pie", "donut"], "pie"))
                .param(choice("appearance", ["circular", "semiCircular"], "circular")),
            Form => component("Give each form a unique name. Fields appear above the buttons.")
                .param(Param::required("name", String))
                .param(Param::required("buttons", slot([Buttons])))
                .param(Param::optional("fields", Type::list(slot([FormControl]))).with_default(json!([]))),
            FormControl => component("Label one input. Use hint for short help text.")
                .param(Param::required("label", String))
                .param(Param::required("input", Type::components(
                    [Input, TextArea, Select, CheckBoxGroup, RadioGroup].into_iter().map(|k| k.name().to_owned())
                        .chain(custom.iter().filter(|d| d.params().iter().any(Param::is_bindable)).map(|d| d.name().to_owned()))
                )))
                .param(Param::optional("hint", String)),
            Input => component("Single-line field. Use a unique field name; set email: true in rules for validation.")
                .param(Param::required("name", String))
                .param(Param::optional("placeholder", String))
                .param(choice("type", ["text", "email", "password", "number", "url"], "text"))
                .param(rules())
                .param(text()),
            TextArea => component("Multi-line field. rows sets the visible height.")
                .param(Param::required("name", String))
                .param(Param::optional("placeholder", String))
                .param(Param::optional("rows", Number))
                .param(rules())
                .param(text()),
            Select => component("Single choice. Bind the item's value, not its label.")
                .param(Param::required("name", String))
                .param(Param::required("items", Type::list(slot([SelectItem]))))
                .param(Param::optional("placeholder", String))
                .param(rules())
                .param(text())
                .param(size()),
            SelectItem => component("Inside Select only. Use a unique value and a readable label.")
                .param(Param::required("value", String))
                .param(Param::required("label", String)),
            CheckBoxGroup => component("Several independent checkboxes. The value maps item names to booleans.")
                .param(Param::required("name", String))
                .param(Param::required("items", Type::list(slot([CheckBoxItem]))))
                .param(rules())
                .param(Param::optional("value", record()).bindable()),
            CheckBoxItem => component("Inside CheckBoxGroup only. name is the key in the group's value.")
                .param(Param::required("label", String))
                .param(Param::required("description", String))
                .param(Param::required("name", String))
                .param(Param::optional("defaultChecked", Boolean)),
            RadioGroup => component("Single choice shown as radio buttons. The value is the chosen item's value.")
                .param(Param::required("name", String))
                .param(Param::required("items", Type::list(slot([RadioItem]))))
                .param(Param::optional("defaultValue", String))
                .param(rules())
                .param(text()),
            RadioItem => component("Inside RadioGroup only. Use a unique value.")
                .param(Param::required("label", String))
                .param(Param::required("description", String))
                .param(Param::required("value", String)),
            SwitchGroup => component("Group of switch toggles. The value maps item names to booleans.")
                .param(Param::required("name", String))
                .param(Param::required("items", Type::list(slot([SwitchItem]))))
                .param(choice("variant", ["clear", "card", "sunk"], "clear"))
                .param(Param::optional("value", record()).bindable()),
            SwitchItem => component("Inside SwitchGroup only. name is the key in the group's value.")
                .param(Param::optional("label", String))
                .param(Param::optional("description", String))
                .param(Param::required("name", String))
                .param(Param::optional("defaultChecked", Boolean)),
            Buttons => component("Ordered button group. Use column when labels are long.")
                .param(Param::required("buttons", Type::list(slot([Button]))))
                .param(choice("direction", ["row", "column"], "row")),
            Button => component("Clickable button. In a form, a primary button validates the fields before it sends, runs a mutation or a custom action.")
                .param(Param::required("label", String))
                .param(Param::optional("action", Type::action()))
                .param(choice("variant", ["primary", "secondary", "tertiary"], "primary"))
                .param(choice("type", ["normal", "destructive"], "normal"))
                .param(choice("size", ["extra-small", "small", "medium", "large"], "medium")),
        }
    }

    /// Optional props may be absent in an evaluated element even with a schema default.
    pub fn default_value(self, prop: &str) -> Option<&'static Value> {
        CATALOG
            .1
            .component(self.name())?
            .params
            .iter()
            .find(|p| p.name == prop)?
            .default
            .as_ref()
    }
}

/// Whether `child` may fill `slot` of `parent`: the slot's schema (or its list
/// items) is unconstrained, or refers to `child` directly or in an `anyOf`.
pub(crate) fn accepts(lib: &openui_lang::Library, parent: &str, slot: &str, child: &str) -> bool {
    let Some(param) = lib
        .component(parent)
        .and_then(|c| c.params.iter().find(|p| p.name == slot))
    else {
        return false;
    };
    let Some(mut schema) = param.schema.as_ref() else {
        return true;
    };
    if schema.get("type").and_then(Json::as_str) == Some("array") {
        match schema.get("items") {
            Some(items) => schema = items,
            None => return true,
        }
    }
    let names = |s: &Json| {
        s.get("$ref")?
            .as_str()?
            .strip_prefix("#/$defs/")
            .map(str::to_owned)
    };
    match schema.get("anyOf").and_then(Json::as_array) {
        Some(options) => options.iter().any(|o| names(o).as_deref() == Some(child)),
        None if schema.as_object().is_some_and(|o| o.is_empty()) => true,
        None => names(schema).as_deref() == Some(child),
    }
}

/// The versioned OpenUI LibrarySpec for `generateSystemPrompt` on the server.
/// Preserve insertion order when transporting it: property order defines the ABI.
pub(crate) fn export(defs: &[ComponentDef], id: &str, version: &str) -> Json {
    let mut spec = json!({
        "id": id, "version": version, "root": Kind::Stack.name(),
        "schema": {"type": "object", "properties": {}, "$defs": {}, "functions": {}, "actions": {}},
        "components": {}, "functions": {}, "actions": {},
    });
    for def in defs {
        let name = def.name();
        spec["schema"]["properties"][name] = reference(name);
        spec["schema"]["$defs"][name] = def.schema();
        spec["components"][name] = json!({
            "signature": def.signature(), "description": def.description(),
        });
    }
    // LibrarySpec §2.3 defines this shared legacy schema. Execution still requires
    // a real action plan; this is not permission to run action-shaped object literals.
    spec["schema"]["$defs"]["ActionExpression"] = json!({"anyOf": [
        {"type": "object", "properties": {"type": {"const": "open_url"}, "url": {"type": "string"}}, "required": ["type", "url"]},
        {"type": "object", "properties": {"type": {"const": "continue_conversation"}, "context": {"type": "string"}}, "required": ["type"]},
        {"type": "object", "properties": {"type": {"type": "string"}, "params": {"type": "object"}}, "required": ["type"]}
    ]});
    spec
}
