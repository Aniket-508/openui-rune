use crate::{Issue, catalog::Kind};
use indexmap::IndexMap;
use openui_lang::{
    Element, Map, Plan, Step, Value,
    rules::{self, Rule},
    runtime::Runtime,
};
use serde_json::{Map as JsonMap, Value as Json};
use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
};

/// Spec §8.1: components past this budget are hidden, not fatal.
const LIMIT: usize = 4096;

#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub(crate) struct Key(pub u64);
impl Key {
    pub fn id(self) -> String {
        format!("oui-{:016x}", self.0)
    }
    fn child(self, item: impl Hash) -> Self {
        let mut hash = DefaultHasher::new();
        (self, item).hash(&mut hash);
        Self(hash.finish())
    }
}

/// Typed reads of evaluated values.
pub(crate) trait Read {
    fn list(&self) -> Option<&[Value]>;
    fn map(&self) -> Option<&Map>;
    fn element(&self) -> Option<&Element>;
    fn num(&self) -> Option<f64>;
    fn bool(&self) -> Option<bool>;
}
impl Read for Value {
    fn list(&self) -> Option<&[Value]> {
        match self {
            Value::List(items) => Some(items),
            _ => None,
        }
    }
    fn map(&self) -> Option<&Map> {
        match self {
            Value::Map(map) => Some(map),
            _ => None,
        }
    }
    fn element(&self) -> Option<&Element> {
        match self {
            Value::Element(e) => Some(e),
            _ => None,
        }
    }
    fn num(&self) -> Option<f64> {
        match self {
            Value::Num(n) => Some(*n),
            _ => None,
        }
    }
    fn bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }
}

pub(crate) fn string<'a>(e: &'a Element, name: &str) -> &'a str {
    e.props
        .get(name)
        .or_else(|| Kind::from_name(&e.name)?.default_value(name))
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// The `$variable` a bindable prop is bound to.
pub(crate) fn binding<'a>(e: &'a Element, name: &str) -> Option<&'a str> {
    match e.props.get(name) {
        Some(Value::Bind(target)) => Some(target),
        _ => None,
    }
}

pub(crate) fn items<'a>(e: &'a Element, slot: &str) -> impl Iterator<Item = &'a Element> {
    e.props
        .get(slot)
        .into_iter()
        .flat_map(|v| v.list().unwrap_or(std::slice::from_ref(v)))
        .filter_map(Read::element)
}

fn identity(e: &Element) -> Option<&str> {
    e.statement
        .as_deref()
        .or_else(|| match Kind::from_name(&e.name)? {
            Kind::Input
            | Kind::TextArea
            | Kind::Select
            | Kind::CheckBoxGroup
            | Kind::RadioGroup
            | Kind::SwitchGroup
            | Kind::Form => Some(string(e, "name")),
            Kind::FormControl => Some(string(e.props.get("input")?.element()?, "name")),
            Kind::TabItem | Kind::AccordionItem => Some(string(e, "value")),
            _ => None,
        })
}

/// A borrowed occurrence. Repeated references share values but not native controls.
/// Keys depend only on the path (parent, slot, identity, ordinal), never on the
/// parse revision, so controls keep focus and state across streamed updates.
#[derive(Clone, Copy)]
pub(crate) struct Node<'a> {
    pub key: Key,
    pub e: &'a Element,
}
impl<'a> Node<'a> {
    pub fn root(parent: Key, e: &'a Element) -> Self {
        Self {
            key: parent.child((e.name.as_str(), identity(e))),
            e,
        }
    }
    pub fn children(self, slot: &'static str) -> impl Iterator<Item = Self> {
        let mut counts = HashMap::new();
        items(self.e, slot).map(move |e| {
            let id = (e.name.as_str(), identity(e));
            let count = counts.entry(id).or_insert(0usize);
            let ordinal = *count;
            *count += 1;
            Self {
                key: self.key.child((slot, id, ordinal)),
                e,
            }
        })
    }
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(crate) struct Address {
    pub scope: Option<String>,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Control {
    Custom,
    Input,
    TextArea,
    Select,
    Radio,
    CheckBoxes,
    Switches,
}
impl Control {
    fn of(kind: Kind) -> Option<Self> {
        Some(match kind {
            Kind::Input => Self::Input,
            Kind::TextArea => Self::TextArea,
            Kind::Select => Self::Select,
            Kind::RadioGroup => Self::Radio,
            Kind::CheckBoxGroup => Self::CheckBoxes,
            Kind::SwitchGroup => Self::Switches,
            _ => return None,
        })
    }
    /// Edited through a native `TextEdit`.
    #[cfg(feature = "native")]
    pub fn text(self) -> bool {
        matches!(self, Self::Input | Self::TextArea)
    }
    /// The value maps item names to booleans.
    pub fn toggles(self) -> bool {
        matches!(self, Self::CheckBoxes | Self::Switches)
    }
    pub fn component_type(self) -> &'static str {
        match self {
            Self::Input | Self::Custom => "input",
            Self::TextArea => "textarea",
            Self::Select => "select",
            Self::Radio => "radio",
            Self::CheckBoxes => "checkbox",
            Self::Switches => "switch",
        }
    }
}

pub(crate) struct Field {
    pub address: Address,
    pub binding: Option<String>,
    /// A string, or an object of booleans for toggle groups.
    pub value: Json,
    pub rules: Vec<Rule>,
    pub error: Option<String>,
    pub control: Control,
    /// Select and radio values, or toggle item names.
    pub options: Vec<String>,
}
impl Field {
    #[cfg(feature = "native")]
    pub fn text(&self) -> &str {
        self.value.as_str().unwrap_or_default()
    }
    #[cfg(feature = "native")]
    pub fn checked(&self, item: &str) -> bool {
        self.value.get(item).and_then(Json::as_bool) == Some(true)
    }
    /// Spec §5.4. An all-unchecked group fails `required`.
    pub fn validate(&mut self) {
        self.error = rules::check(&Value::from_json(&self.value), &self.rules);
    }
    /// The native widget to focus when this field is invalid.
    pub fn focus(&self, key: Key) -> Option<String> {
        match self.control {
            Control::Input | Control::TextArea | Control::Custom => Some(key.id()),
            Control::Select => Some(format!("{}-trigger", key.id())),
            _ => None,
        }
    }
}
/// Anything pressable: Button, an actionable ListItem, or a FollowUpItem.
pub(crate) struct Button {
    pub scope: Option<String>,
    pub validates: bool,
    pub plan: Option<Plan>,
}
#[derive(Default)]
pub(crate) struct Mount {
    pub fields: IndexMap<Key, Field>,
    pub buttons: IndexMap<Key, Button>,
    /// The selected TabItem, or the open AccordionItem ("" when all are closed).
    pub choices: HashMap<Key, String>,
    pub tables: HashSet<Key>,
    pub statements: HashMap<String, Key>,
    pub issues: Vec<Issue>,
    pub hidden: HashSet<Key>,
    count: usize,
}

/// What a mount reads besides the tree: the previous mount, the page's state
/// and form fields, and the library's slot rules.
#[derive(Clone, Copy)]
pub(crate) struct Context<'a> {
    pub previous: &'a Mount,
    pub runtime: &'a Runtime,
    pub library: &'a crate::Library,
}

impl Mount {
    pub fn build(root: Option<Node<'_>>, cx: Context<'_>) -> Self {
        let mut mounted = Self::default();
        if let Some(node) = root {
            mounted.visit(node, None, cx);
        }
        mounted
    }
    fn visit(&mut self, node: Node, scope: Option<&str>, cx: Context<'_>) {
        let Node { key, e } = node;
        if self.count == LIMIT {
            self.hidden.insert(key);
            if !self.issues.iter().any(|i| i.code == "limit-exceeded") {
                let mut issue = Issue::new(
                    "limit-exceeded",
                    "Too many components; the rest are not displayed",
                );
                issue.component = Some(e.name.clone());
                self.issues.push(issue);
            }
            return;
        }
        self.count += 1;
        let kind = Kind::from_name(&e.name);
        if let Some(name) = &e.statement {
            self.statements.entry(name.clone()).or_insert(key);
        }
        let mut scope = scope;
        let slots: &[&str] = match kind {
            Some(Kind::Form) => {
                scope = Some(string(e, "name"));
                &["fields", "buttons", "children"]
            }
            Some(Kind::Stack | Kind::Card) => &["children"],
            Some(Kind::FormControl) => &["input"],
            Some(Kind::Buttons) => &["buttons"],
            Some(Kind::Button) => {
                let plan = plan(e, "action").or_else(|| plan(e, "share"));
                // Upstream react-ui: inside a form, a primary button validates
                // before an action that leaves the page or changes data.
                let validates = scope.is_some()
                    && string(e, "variant") == "primary"
                    && plan.as_ref().is_none_or(|plan| {
                        plan.steps.iter().any(|s| {
                            matches!(
                                s,
                                Step::ToAssistant { .. }
                                    | Step::Custom { .. }
                                    | Step::Run { mutation: true, .. }
                            )
                        })
                    });
                self.press(key, scope, validates, plan);
                &[]
            }
            Some(Kind::ListItem) => {
                if let Some(plan) = plan(e, "action") {
                    self.press(key, None, false, Some(plan));
                }
                &[]
            }
            Some(Kind::FollowUpItem) => {
                let message = string(e, "text");
                let say = Step::ToAssistant {
                    message: message.to_owned(),
                    context: None,
                };
                let plan = Plan { steps: vec![say] };
                self.press(key, None, false, Some(plan));
                &[]
            }
            Some(
                k @ (Kind::Input
                | Kind::TextArea
                | Kind::Select
                | Kind::RadioGroup
                | Kind::CheckBoxGroup
                | Kind::SwitchGroup),
            ) => {
                let control = Control::of(k).expect("a form control kind");
                let field = field(e, control, scope, cx.runtime);
                self.mount_field(key, field, cx.previous);
                &["items"]
            }
            Some(Kind::Tabs | Kind::Accordion) => {
                let values = || {
                    items(e, "items")
                        .filter(|t| matches!(t.name.as_str(), "TabItem" | "AccordionItem"))
                        .map(|t| string(t, "value"))
                };
                let closable = kind == Some(Kind::Accordion);
                if let Some(value) = cx
                    .previous
                    .choices
                    .get(&key)
                    .filter(|s| (closable && s.is_empty()) || values().any(|v| v == s.as_str()))
                    .map(String::as_str)
                    .or_else(|| values().next())
                {
                    self.choices.insert(key, value.into());
                }
                &["items"]
            }
            Some(Kind::TabItem | Kind::AccordionItem) => &["content"],
            Some(Kind::Steps | Kind::ListBlock | Kind::FollowUpBlock) => &["items"],
            Some(Kind::Table) => {
                self.tables.insert(key);
                &["columns"]
            }
            Some(Kind::Col) => &["data"],
            Some(Kind::BarChart | Kind::HorizontalBarChart | Kind::LineChart) => {
                if !series_fit(e) {
                    self.reject(
                        node,
                        "Chart requires up to 512 labels and series of matching finite numbers or null",
                    );
                }
                &["series"]
            }
            Some(Kind::PieChart) => {
                if !slices_fit(e) {
                    self.reject(
                        node,
                        "PieChart requires up to 512 labels with one non-negative number each",
                    );
                }
                &[]
            }
            None if cx.library.is_field(&e.name) => {
                self.mount_field(
                    key,
                    field(e, Control::Custom, scope, cx.runtime),
                    cx.previous,
                );
                self.press(key, scope, scope.is_some(), plan(e, "action"));
                &[]
            }
            _ => &[],
        };
        for &slot in slots {
            for child in node.children(slot) {
                if !cx.library.accepts(&e.name, slot, &child.e.name) {
                    self.reject(child, "Component not allowed in this slot");
                    continue;
                }
                // Only the selected tab and the open section are mounted.
                if matches!(kind, Some(Kind::Tabs | Kind::Accordion))
                    && self
                        .choices
                        .get(&key)
                        .is_none_or(|v| v != string(child.e, "value"))
                {
                    continue;
                }
                self.visit(child, scope, cx);
            }
        }
    }
    fn press(&mut self, key: Key, scope: Option<&str>, validates: bool, plan: Option<Plan>) {
        self.buttons.insert(
            key,
            Button {
                scope: scope.map(str::to_owned),
                validates,
                plan,
            },
        );
    }
    fn mount_field(&mut self, key: Key, mut field: Field, previous: &Mount) {
        if previous
            .fields
            .get(&key)
            .is_some_and(|old| old.error.is_some())
        {
            field.validate();
        }
        self.fields.insert(key, field);
    }
    fn reject(&mut self, node: Node, message: &str) {
        self.hidden.insert(node.key);
        let mut issue = Issue::new("type-mismatch", message);
        issue.statement_id = node.e.statement.clone();
        issue.component = Some(node.e.name.clone());
        self.issues.push(issue);
    }
}

fn plan(e: &Element, prop: &str) -> Option<Plan> {
    match e.props.get(prop) {
        Some(Value::Plan(plan)) => Some(plan.clone()),
        _ => None,
    }
}

/// A user edit wins over a literal `value`; a `$binding` always reflects state.
fn field(e: &Element, control: Control, scope: Option<&str>, runtime: &Runtime) -> Field {
    let address = Address {
        scope: scope.map(str::to_owned),
        name: string(e, "name").into(),
    };
    let binding = binding(e, "value").map(str::to_owned);
    let current = match &binding {
        Some(name) => runtime.store().get(name).cloned(),
        None => Some(runtime.field(scope, &address.name))
            .filter(|v| !v.is_null())
            .or_else(|| e.props.get("value").filter(|v| !v.is_null()).cloned()),
    };
    let (item, option) = match control {
        Control::Select => ("SelectItem", "value"),
        Control::Radio => ("RadioItem", "value"),
        Control::CheckBoxes => ("CheckBoxItem", "name"),
        Control::Switches => ("SwitchItem", "name"),
        Control::Input | Control::TextArea | Control::Custom => ("", ""),
    };
    let entries = || items(e, "items").filter(move |i| i.name == item);
    let options = entries().map(|i| string(i, option).to_owned()).collect();
    let value = if control.toggles() {
        let mut map = JsonMap::new();
        for i in entries() {
            let name = string(i, "name");
            let on = current
                .as_ref()
                .and_then(|v| v.map()?.get(name)?.bool())
                .or_else(|| i.props.get("defaultChecked")?.bool())
                .unwrap_or(false);
            map.insert(name.to_owned(), Json::Bool(on));
        }
        Json::Object(map)
    } else {
        let text = current
            .as_ref()
            .and_then(Value::as_str)
            .or_else(|| (control == Control::Radio).then(|| string(e, "defaultValue")))
            .unwrap_or_default();
        Json::String(text.to_owned())
    };
    Field {
        address,
        binding,
        value,
        rules: e.props.get("rules").map(rules::parse).unwrap_or_default(),
        error: None,
        control,
        options,
    }
}

fn finite(v: &Value) -> Option<f64> {
    v.num().filter(|f| f.abs() <= 1e30)
}

fn series_fit(e: &Element) -> bool {
    let n = e
        .props
        .get("labels")
        .and_then(Read::list)
        .map_or(0, <[Value]>::len);
    n <= 512
        && items(e, "series").all(|series| {
            series
                .props
                .get("values")
                .and_then(Read::list)
                .is_some_and(|a| {
                    a.len() == n && a.iter().all(|v| v.is_null() || finite(v).is_some())
                })
        })
}

fn slices_fit(e: &Element) -> bool {
    let len = |name| e.props.get(name).and_then(Read::list).map(<[Value]>::len);
    let values = e
        .props
        .get("values")
        .and_then(Read::list)
        .unwrap_or_default();
    len("labels").is_some_and(|n| n <= 512)
        && len("labels") == len("values")
        && values.iter().all(|v| finite(v).is_some_and(|f| f >= 0.))
}
