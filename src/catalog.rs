//! The Rune component ABI, matching the official `openuiLibrary` by name and
//! positional signature. Append optional parameters; never move existing slots.
//! [`export`] writes the very same definitions used to parse a response.

use std::sync::LazyLock;

use openui::{ComponentDef, Library, Param, Type, Value};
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

static LIBRARY: LazyLock<Library> =
    LazyLock::new(|| build(&[]).expect("invalid Rune component catalog"));

pub(crate) fn build(custom: &[ComponentDef]) -> Result<Library, openui::LibraryError> {
    let mut builder = Library::builder().root(Kind::Stack.name());
    for &kind in Kind::ALL {
        builder = builder.component(kind.definition(custom));
    }
    for def in custom {
        builder = builder.component(def.clone());
    }
    builder.build()
}

/// A cheap handle to the validated definitions, shared across response sessions.
pub fn library() -> Library {
    LIBRARY.clone()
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

fn rules() -> Param {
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
                .param(Param::optional("fields", Type::list(slot([FormControl]))).with_default(Value::array([]))),
            FormControl => component("Label one input. Use hint for short help text.")
                .param(Param::required("label", String))
                .param(Param::required("input", slot([Input, TextArea, Select, CheckBoxGroup, RadioGroup])))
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

    fn param(self, name: &str) -> Option<&'static Param> {
        LIBRARY
            .component(self.name())?
            .params()
            .iter()
            .find(|p| p.name() == name)
    }

    /// Optional props may be absent in an evaluated element even with a schema default.
    pub fn default_value(self, prop: &str) -> Option<&'static Value> {
        self.param(prop)?.default_value()
    }
}

pub(crate) fn accepts(lib: &Library, parent: &str, slot: &str, child: &str) -> bool {
    let Some(param) = lib
        .component(parent)
        .and_then(|c| c.params().iter().find(|p| p.name() == slot))
    else {
        return false;
    };
    let ty = match param.ty() {
        Type::List(item) => item.as_ref(),
        ty => ty,
    };
    match ty {
        Type::Any => true,
        Type::Component(names) => names.is_empty() || names.iter().any(|name| name == child),
        _ => false,
    }
}

fn reference(name: &str) -> Json {
    json!({"$ref": format!("#/$defs/{name}")})
}

// Only the types used in this catalog. The signature comes directly from openui,
// including $binding<T>, which is deliberately absent from the JSON Schema.
fn schema(ty: &Type) -> Json {
    match ty {
        Type::Any => json!({}),
        Type::String => json!({"type": "string"}),
        Type::Number => json!({"type": "number"}),
        Type::Boolean => json!({"type": "boolean"}),
        Type::Enum(values) if values.iter().any(|v| v.as_str().is_none()) => {
            json!({"enum": values.iter().map(crate::json_value).collect::<Vec<_>>()})
        }
        Type::Enum(values) => json!({
            "type": "string",
            "enum": values.iter().map(|v| v.as_str().expect("string enum")).collect::<Vec<_>>(),
        }),
        Type::List(item) => {
            let mut array = json!({"type": "array"});
            array["items"] = schema(item);
            array
        }
        Type::Object(fields) => object_schema(fields),
        Type::Component(names) if names.len() == 1 => reference(&names[0]),
        Type::Component(names) if !names.is_empty() => {
            let mut union = json!({});
            union["anyOf"] = names.iter().map(|name| reference(name)).collect();
            union
        }
        Type::Union(options) => {
            let mut union = json!({});
            union["anyOf"] = options.iter().map(schema).collect();
            union
        }
        Type::Action(names) if names.is_empty() => reference("ActionExpression"),
        _ => panic!("missing LibrarySpec encoding for {ty:?}"),
    }
}

fn object_schema(params: &[Param]) -> Json {
    let mut object = json!({"type": "object", "properties": {}});
    let mut required = Vec::new();
    // Positional order is property order. Upstream allows a required parameter
    // after optional ones (`SwitchItem(label?, description?, name)`), so no ordering check.
    for param in params {
        let mut prop = schema(param.ty());
        if let Some(default) = param.default_value() {
            prop["default"] = crate::json_value(default);
        }
        if param.is_required() {
            required.push(Json::from(param.name()));
        }
        object["properties"][param.name()] = prop;
    }
    object["required"] = Json::Array(required);
    object
}

/// The versioned OpenUI LibrarySpec for `generateSystemPrompt` on the server.
/// Preserve insertion order when transporting it: property order defines the ABI.
pub(crate) fn export(library: &Library, id: &str, version: &str) -> Json {
    let mut spec = json!({
        "id": id, "version": version, "root": library.root(),
        "schema": {"type": "object", "properties": {}, "$defs": {}, "functions": {}, "actions": {}},
        "components": {}, "functions": {}, "actions": {},
    });
    for component in library.components() {
        let name = component.name();
        let mut def = object_schema(component.params());
        def["description"] = Json::from(component.description());
        spec["schema"]["properties"][name] = reference(name);
        spec["schema"]["$defs"][name] = def;
        spec["components"][name] = json!({
            "signature": component.signature(), "description": component.description(),
        });
    }
    // LibrarySpec §2.3 defines this shared legacy schema. Execution still requires
    // a real ActionPlan; this is not permission to run action-shaped object literals.
    spec["schema"]["$defs"]["ActionExpression"] = json!({"anyOf": [
        {"type": "object", "properties": {"type": {"const": "open_url"}, "url": {"type": "string"}}, "required": ["type", "url"]},
        {"type": "object", "properties": {"type": {"const": "continue_conversation"}, "context": {"type": "string"}}, "required": ["type"]},
        {"type": "object", "properties": {"type": {"type": "string"}, "params": {"type": "object"}}, "required": ["type"]}
    ]});
    spec
}
