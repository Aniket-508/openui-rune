//! Model-callable component definitions. One ordered definition gives the
//! positional signature the parser reads and the JSON Schema the prompt shows.

use serde_json::{Value as Json, json};

/// The type a parameter accepts. It shapes the signature shown to the model
/// and the schema the parser checks arguments against.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Type {
    /// Anything.
    Any,
    /// A string.
    String,
    /// A number.
    Number,
    /// A boolean.
    Boolean,
    /// One of the listed JSON literals.
    Enum(Vec<Json>),
    /// A list written with `[...]`.
    List(Box<Type>),
    /// An object with the listed fields, in order. Unlisted keys are kept unchecked.
    Object(Vec<Param>),
    /// One of the named components.
    Component(Vec<String>),
    /// An action, printed as `ActionExpression`.
    Action,
    /// Any of several types.
    Union(Vec<Type>),
}

impl Type {
    /// One of the given literal values.
    pub fn one_of<V: Into<Json>>(values: impl IntoIterator<Item = V>) -> Self {
        Self::Enum(values.into_iter().map(Into::into).collect())
    }

    /// A list of `item`.
    pub fn list(item: Type) -> Self {
        Self::List(Box::new(item))
    }

    /// An object with the given fields, in order.
    pub fn object(fields: impl IntoIterator<Item = Param>) -> Self {
        Self::Object(fields.into_iter().collect())
    }

    /// One of the named components.
    pub fn components<S: Into<String>>(names: impl IntoIterator<Item = S>) -> Self {
        Self::Component(names.into_iter().map(Into::into).collect())
    }

    /// Any action.
    pub fn action() -> Self {
        Self::Action
    }

    /// Any of the given types.
    pub fn union(types: impl IntoIterator<Item = Type>) -> Self {
        Self::Union(types.into_iter().collect())
    }

    fn write_signature(&self, out: &mut String) {
        match self {
            Self::Any => out.push_str("any"),
            Self::String => out.push_str("string"),
            Self::Number => out.push_str("number"),
            Self::Boolean => out.push_str("boolean"),
            Self::Enum(values) => {
                for (i, v) in values.iter().enumerate() {
                    if i > 0 {
                        out.push_str(" | ");
                    }
                    match v {
                        Json::String(s) => {
                            out.push('"');
                            out.push_str(s);
                            out.push('"');
                        }
                        other => out.push_str(&other.to_string()),
                    }
                }
            }
            Self::List(item) => {
                let grouped = item.is_alternation();
                if grouped {
                    out.push('(');
                }
                item.write_signature(out);
                if grouped {
                    out.push(')');
                }
                out.push_str("[]");
            }
            Self::Object(fields) => {
                out.push('{');
                for (i, field) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    field.write_signature(out);
                }
                out.push('}');
            }
            Self::Component(names) => out.push_str(&names.join(" | ")),
            Self::Action => out.push_str("ActionExpression"),
            Self::Union(options) => {
                for (i, option) in options.iter().enumerate() {
                    if i > 0 {
                        out.push_str(" | ");
                    }
                    option.write_signature(out);
                }
            }
        }
    }

    /// The printed form has a top-level `|`, so a list must parenthesize it.
    fn is_alternation(&self) -> bool {
        match self {
            Self::Enum(values) => values.len() > 1,
            Self::Component(names) => names.len() > 1,
            Self::Union(options) => options.len() > 1,
            _ => false,
        }
    }

    /// The LibrarySpec JSON Schema (prompt.md §2.3). `$binding<T>` lives only in
    /// the signature, never in the schema.
    fn schema(&self) -> Json {
        match self {
            Self::Any => json!({}),
            Self::String => json!({"type": "string"}),
            Self::Number => json!({"type": "number"}),
            Self::Boolean => json!({"type": "boolean"}),
            Self::Enum(values) if values.iter().all(Json::is_string) => {
                json!({"type": "string", "enum": values})
            }
            Self::Enum(values) => json!({"enum": values}),
            Self::List(item) => json!({"type": "array", "items": item.schema()}),
            Self::Object(fields) => object_schema(fields),
            Self::Component(names) if names.len() == 1 => reference(&names[0]),
            Self::Component(names) => {
                json!({"anyOf": names.iter().map(|n| reference(n)).collect::<Vec<_>>()})
            }
            Self::Union(options) => {
                json!({"anyOf": options.iter().map(Type::schema).collect::<Vec<_>>()})
            }
            Self::Action => reference("ActionExpression"),
        }
    }
}

pub(crate) fn reference(name: &str) -> Json {
    json!({"$ref": format!("#/$defs/{name}")})
}

/// Positional order is property order. Upstream allows a required parameter
/// after optional ones (`SwitchItem(label?, description?, name)`).
pub(crate) fn object_schema(params: &[Param]) -> Json {
    let mut properties = serde_json::Map::new();
    let mut required = Vec::new();
    for param in params {
        let mut prop = param.ty.schema();
        if let Some(default) = &param.default {
            prop["default"] = default.clone();
        }
        if param.required {
            required.push(Json::from(param.name.as_str()));
        }
        properties.insert(param.name.clone(), prop);
    }
    json!({"type": "object", "properties": properties, "required": required})
}

/// A positional parameter of a component, or a field of an object type.
#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    name: String,
    ty: Type,
    required: bool,
    default: Option<Json>,
    bindable: bool,
}

impl Param {
    /// A parameter that must be present and not null.
    pub fn required(name: impl Into<String>, ty: Type) -> Self {
        Self::new(name.into(), ty, true)
    }

    /// A parameter that may be left out or passed as `null`.
    pub fn optional(name: impl Into<String>, ty: Type) -> Self {
        Self::new(name.into(), ty, false)
    }

    fn new(name: String, ty: Type, required: bool) -> Self {
        Self {
            name,
            ty,
            required,
            default: None,
            bindable: false,
        }
    }

    /// The value used when the argument is missing or invalid.
    pub fn with_default(mut self, value: impl Into<Json>) -> Self {
        self.default = Some(value.into());
        self
    }

    /// Marks a component prop as two-way bindable to a `$variable` (spec §5.2).
    pub fn bindable(mut self) -> Self {
        self.bindable = true;
        self
    }

    /// The parameter name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The accepted type.
    pub fn ty(&self) -> &Type {
        &self.ty
    }

    /// True when the parameter is required.
    pub fn is_required(&self) -> bool {
        self.required
    }

    /// The default value, if any.
    pub fn default_value(&self) -> Option<&Json> {
        self.default.as_ref()
    }

    /// True when the prop binds to a `$variable`.
    pub fn is_bindable(&self) -> bool {
        self.bindable
    }

    fn write_signature(&self, out: &mut String) {
        out.push_str(&self.name);
        if !self.required {
            out.push('?');
        }
        out.push_str(": ");
        if self.bindable {
            out.push_str("$binding<");
            self.ty.write_signature(out);
            out.push('>');
        } else {
            self.ty.write_signature(out);
        }
    }
}

/// A component the model can call by name with positional arguments.
#[derive(Clone, Debug, PartialEq)]
pub struct ComponentDef {
    name: String,
    description: String,
    params: Vec<Param>,
}

impl ComponentDef {
    /// A component with no props yet.
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            params: Vec::new(),
        }
    }

    /// Appends the next positional prop.
    pub fn param(mut self, param: Param) -> Self {
        self.params.push(param);
        self
    }

    /// The component name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The description shown to models.
    pub fn description(&self) -> &str {
        &self.description
    }

    /// The props in positional order.
    pub fn params(&self) -> &[Param] {
        &self.params
    }

    /// The model-facing signature, for example
    /// `Badge(label: string, tone?: string)`.
    pub fn signature(&self) -> String {
        let mut out = String::new();
        out.push_str(&self.name);
        out.push('(');
        for (i, param) in self.params.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            param.write_signature(&mut out);
        }
        out.push(')');
        out
    }

    /// The component's LibrarySpec schema: its params as an object, plus its description.
    pub(crate) fn schema(&self) -> Json {
        let mut def = object_schema(&self.params);
        def["description"] = Json::from(self.description.as_str());
        def
    }
}
