//! The Rune component ABI. Append optional parameters; never move existing slots.
//! [`spec`] exports the very same definitions used to parse a response.

use std::sync::LazyLock;

use openui::{ComponentDef, Library, Param, Type, Value};
use serde_json::{Value as Json, json};

pub const ID: &str = "openui-rune";
pub const VERSION: &str = "0.1.0";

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
    Stack, Card, TextContent, Form, FormControl, Input, Buttons, Button,
    Select, SelectItem, Tabs, TabItem, Table, Col, BarChart, Series,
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

fn content(custom: &[ComponentDef]) -> Type {
    use Kind::*;
    let builtins = [
        Stack,
        Card,
        TextContent,
        Form,
        FormControl,
        Input,
        Buttons,
        Button,
        Select,
        Tabs,
        Table,
        BarChart,
    ];
    Type::list(Type::components(
        builtins
            .into_iter()
            .map(|kind| kind.name().to_owned())
            .chain(custom.iter().map(|def| def.name().to_owned())),
    ))
}

// The first choice is the default. Button.type is contextual, not a fixed choice.
fn choice<const N: usize>(name: &str, choices: [&str; N]) -> Param {
    Param::optional(name, Type::one_of(choices)).with_default(choices[0])
}

fn size() -> Param {
    choice("size", ["medium", "small", "large"])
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

impl Kind {
    fn definition(self, custom: &[ComponentDef]) -> ComponentDef {
        use Kind::*;
        use Type::{Boolean, Number, String};
        let component = |description| ComponentDef::new(self.name(), description);
        let value = || Param::optional("value", String).bindable();
        match self {
            Stack | Card => {
                let container = if self == Stack {
                    component("Page root or nested layout. Defaults to a column; use row for horizontal content.")
                        .param(Param::required("children", content(custom)))
                } else {
                    component("Group related content. Use clear for an unframed group.")
                        .param(Param::required("children", content(custom)))
                        .param(choice("variant", ["card", "clear"]))
                };
                container
                    .param(choice("direction", ["column", "row"]))
                    .param(choice("gap", ["m", "none", "s", "l"]))
                    .param(choice("align", ["stretch", "start", "center", "end"]))
                    .param(choice("justify", ["start", "center", "end", "between"]))
                    .param(Param::optional("wrap", Boolean).with_default(false))
            }
            TextContent => component("Plain text, not markup. Use large-heavy for a title.")
                .param(Param::required("text", String))
                .param(choice("size", ["default", "small", "large", "small-heavy", "large-heavy"])),
            Form => component("Give each form a unique name. Fields appear above the buttons.")
                .param(Param::required("name", String))
                .param(Param::required("buttons", slot([Buttons])))
                .param(Param::optional("fields", Type::list(slot([FormControl]))).with_default(Value::array([]))),
            FormControl => component("Label an input or select. Use hint for short help text.")
                .param(Param::required("label", String))
                .param(Param::required("input", slot([Input, Select])))
                .param(Param::optional("hint", String)),
            Input => component("Single-line field. Use a unique field name; set email: true in rules for validation.")
                .param(Param::required("name", String))
                .param(Param::optional("placeholder", String))
                .param(choice("type", ["text", "email"]))
                .param(rules())
                .param(value()),
            Buttons => component("Ordered button group. Use column when labels are long.")
                .param(Param::required("buttons", Type::list(slot([Button]))))
                .param(choice("direction", ["row", "column"])),
            Button => component("Provide an explicit action. Only the first form button defaults to submit; use type button to skip validation.")
                .param(Param::required("label", String))
                .param(Param::optional("action", Type::action()))
                .param(choice("variant", ["primary", "secondary"]))
                .param(Param::optional("type", Type::one_of(["submit", "button"])))
                .param(size()),
            Select => component("Single choice. Bind the item's value, not its label.")
                .param(Param::required("name", String))
                .param(Param::required("items", Type::list(slot([SelectItem]))))
                .param(Param::optional("placeholder", String))
                .param(rules())
                .param(value())
                .param(size()),
            SelectItem => component("Inside Select only. Use a unique value and a readable label.")
                .param(Param::required("value", String))
                .param(Param::required("label", String)),
            Tabs => component("Alternate views of related content. Put the initial tab first.")
                .param(Param::required("items", Type::list(slot([TabItem])))),
            TabItem => component("Inside Tabs only. Use a stable unique value and a short trigger label.")
                .param(Param::required("value", String))
                .param(Param::required("trigger", String))
                .param(Param::required("content", content(custom))),
            Table => component("Compare rows of data. All columns should have equal length.")
                .param(Param::required("columns", Type::list(slot([Col])))),
            Col => component("Inside Table only. Provide one cell per row in row order.")
                .param(Param::required("label", String))
                .param(Param::required("data", Type::list(Type::union([String, Number]))))
                .param(Param::optional("type", Type::one_of(["string", "number"]))),
            BarChart => component("Compare categories with bars. Provide one label per value; height is in pixels.")
                .param(Param::required("labels", Type::list(String)))
                .param(Param::required("series", Type::list(slot([Series]))))
                .param(choice("variant", ["vertical", "horizontal"]))
                .param(Param::optional("xLabel", String))
                .param(Param::optional("yLabel", String))
                .param(Param::optional("height", Number)),
            Series => component("Inside BarChart only. Give a series name and one finite number per label.")
                .param(Param::required("category", String))
                .param(Param::required("values", Type::list(Number))),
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

    /// The runtime checks for a component, but leaves named slot membership to the host.
    pub fn accepts(self, slot: &str, child: Kind) -> bool {
        accepts(&LIBRARY, self.name(), slot, child.name())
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
    matches!(ty, Type::Component(names) if names.iter().any(|name| name == child))
}

fn reference(name: &str) -> Json {
    json!({"$ref": format!("#/$defs/{name}")})
}

// Only the types used in this catalog. The signature comes directly from openui,
// including $binding<T>, which is deliberately absent from the JSON Schema.
fn schema(ty: &Type) -> Json {
    match ty {
        Type::String => json!({"type": "string"}),
        Type::Number => json!({"type": "number"}),
        Type::Boolean => json!({"type": "boolean"}),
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
    let mut optional = false;
    for param in params {
        let mut prop = schema(param.ty());
        if let Some(default) = param.default_value() {
            prop["default"] = crate::json_value(default);
        }
        if param.is_required() {
            assert!(!optional, "required parameters must precede optional ones");
            required.push(Json::from(param.name()));
        } else {
            optional = true;
        }
        object["properties"][param.name()] = prop;
    }
    object["required"] = Json::Array(required);
    object
}

/// The versioned OpenUI LibrarySpec for `generateSystemPrompt` on the server.
/// Preserve insertion order when transporting it: property order defines the ABI.
pub fn spec() -> Json {
    export(&LIBRARY, ID, VERSION)
}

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
