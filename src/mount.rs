use crate::{Issue, catalog::Kind, json_value, validation};
use indexmap::IndexMap;
use openui::{ActionStep, Element, RunKind, Value};
use serde_json::{Map, Value as Json};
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

pub(crate) fn string<'a>(e: &'a Element, name: &str) -> &'a str {
    e.prop(name)
        .or_else(|| Kind::from_name(e.component())?.default_value(name))
        .and_then(Value::as_str)
        .unwrap_or_default()
}

pub(crate) fn items<'a>(e: &'a Element, slot: &str) -> impl Iterator<Item = &'a Element> {
    e.prop(slot)
        .into_iter()
        .flat_map(|v| v.as_array().unwrap_or(std::slice::from_ref(v)))
        .filter_map(Value::as_element)
}

fn identity(e: &Element) -> Option<&str> {
    e.statement()
        .or_else(|| match Kind::from_name(e.component())? {
            Kind::Input
            | Kind::TextArea
            | Kind::Select
            | Kind::CheckBoxGroup
            | Kind::RadioGroup
            | Kind::SwitchGroup
            | Kind::Form => Some(string(e, "name")),
            Kind::FormControl => Some(string(e.prop("input")?.as_element()?, "name")),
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
            key: parent.child((e.component(), identity(e))),
            e,
        }
    }
    pub fn children(self, slot: &'static str) -> impl Iterator<Item = Self> {
        let mut counts = HashMap::new();
        items(self.e, slot).map(move |e| {
            let id = (e.component(), identity(e));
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
    pub fn text(self) -> bool {
        matches!(self, Self::Input | Self::TextArea)
    }
    /// The value maps item names to booleans.
    pub fn toggles(self) -> bool {
        matches!(self, Self::CheckBoxes | Self::Switches)
    }
    pub fn component_type(self) -> &'static str {
        match self {
            Self::Input => "input",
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
    pub rules: Json,
    pub error: Option<String>,
    pub control: Control,
    /// Select and radio values, or toggle item names.
    pub options: Vec<String>,
}
impl Field {
    pub fn text(&self) -> &str {
        self.value.as_str().unwrap_or_default()
    }
    pub fn checked(&self, item: &str) -> bool {
        self.value.get(item).and_then(Json::as_bool) == Some(true)
    }
    pub fn validate(&mut self) {
        // An unchecked group counts as empty for `required`.
        let value = if self.control.toggles() {
            Json::Object(
                self.value
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter(|(_, v)| v.as_bool() == Some(true))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
            )
        } else {
            self.value.clone()
        };
        self.error = validation::validate(&value, &self.rules);
    }
    /// The native widget to focus when this field is invalid.
    pub fn focus(&self, key: Key) -> Option<String> {
        match self.control {
            Control::Input | Control::TextArea => Some(key.id()),
            Control::Select => Some(format!("{}-trigger", key.id())),
            _ => None,
        }
    }
}
/// Anything pressable: Button, an actionable ListItem, or a FollowUpItem.
pub(crate) struct Button {
    pub scope: Option<String>,
    pub validates: bool,
    pub steps: Option<Vec<ActionStep>>,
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

impl Mount {
    pub fn build(
        root: Option<Node<'_>>,
        previous: &Mount,
        edits: &HashMap<Address, Json>,
        library: Option<&crate::Library>,
    ) -> Self {
        let mut mounted = Self::default();
        if let Some(node) = root {
            mounted.visit(node, None, previous, edits, library);
        }
        mounted
    }
    fn visit(
        &mut self,
        node: Node,
        scope: Option<&str>,
        previous: &Mount,
        edits: &HashMap<Address, Json>,
        library: Option<&crate::Library>,
    ) {
        let Node { key, e } = node;
        if self.count == LIMIT {
            self.hidden.insert(key);
            if !self.issues.iter().any(|i| i.code == "limit-exceeded") {
                let mut issue = Issue::new(
                    "limit-exceeded",
                    "Too many components; the rest are not displayed",
                );
                issue.component = Some(e.component().into());
                self.issues.push(issue);
            }
            return;
        }
        self.count += 1;
        let kind = Kind::from_name(e.component());
        if let Some(name) = e.statement() {
            self.statements.entry(name.into()).or_insert(key);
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
                let steps = e
                    .prop("action")
                    .or_else(|| e.prop("share"))
                    .and_then(Value::as_action)
                    .map(|plan| plan.steps().to_vec());
                // Upstream react-ui: inside a form, a primary button validates
                // before an action that leaves the page or changes data.
                let validates = scope.is_some()
                    && string(e, "variant") == "primary"
                    && steps.as_deref().is_none_or(|steps| {
                        steps.iter().any(|s| {
                            matches!(
                                s,
                                ActionStep::ToAssistant { .. }
                                    | ActionStep::Custom { .. }
                                    | ActionStep::Run {
                                        kind: RunKind::Mutation,
                                        ..
                                    }
                            )
                        })
                    });
                self.press(key, scope, validates, steps);
                &[]
            }
            Some(Kind::ListItem) => {
                let steps = e
                    .prop("action")
                    .and_then(Value::as_action)
                    .map(|plan| plan.steps().to_vec());
                if steps.is_some() {
                    self.press(key, None, false, steps);
                }
                &[]
            }
            Some(Kind::FollowUpItem) => {
                let message = string(e, "text").to_owned();
                let say = ActionStep::ToAssistant {
                    message,
                    context: None,
                };
                self.press(key, None, false, Some(vec![say]));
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
                let field = field(e, control, scope, edits);
                self.mount_field(key, field, previous);
                &["items"]
            }
            Some(Kind::Tabs | Kind::Accordion) => {
                let values = || {
                    items(e, "items")
                        .filter(|t| matches!(t.component(), "TabItem" | "AccordionItem"))
                        .map(|t| string(t, "value"))
                };
                let closable = kind == Some(Kind::Accordion);
                if let Some(value) = previous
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
            _ => &[],
        };
        for &slot in slots {
            for child in node.children(slot) {
                if library.is_some_and(|lib| !lib.accepts(e.component(), slot, child.e.component()))
                {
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
                self.visit(child, scope, previous, edits, library);
            }
        }
    }
    fn press(
        &mut self,
        key: Key,
        scope: Option<&str>,
        validates: bool,
        steps: Option<Vec<ActionStep>>,
    ) {
        self.buttons.insert(
            key,
            Button {
                scope: scope.map(str::to_owned),
                validates,
                steps,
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
        issue.statement_id = node.e.statement().map(str::to_owned);
        issue.component = Some(node.e.component().into());
        self.issues.push(issue);
    }
}

/// A user edit wins over a literal `value`; a `$binding` always reflects state.
fn field(
    e: &Element,
    control: Control,
    scope: Option<&str>,
    edits: &HashMap<Address, Json>,
) -> Field {
    let address = Address {
        scope: scope.map(str::to_owned),
        name: string(e, "name").into(),
    };
    let binding = e
        .props()
        .iter()
        .find(|p| p.name() == "value")
        .and_then(|p| p.binding())
        .map(str::to_owned);
    let current = binding
        .is_none()
        .then(|| edits.get(&address).cloned())
        .flatten()
        .or_else(|| e.prop("value").filter(|v| !v.is_null()).map(json_value));
    let (item, option) = match control {
        Control::Select => ("SelectItem", "value"),
        Control::Radio => ("RadioItem", "value"),
        Control::CheckBoxes => ("CheckBoxItem", "name"),
        Control::Switches => ("SwitchItem", "name"),
        Control::Input | Control::TextArea => ("", ""),
    };
    let entries = || items(e, "items").filter(move |i| i.component() == item);
    let options = entries().map(|i| string(i, option).to_owned()).collect();
    let value = if control.toggles() {
        let mut map = Map::new();
        for i in entries() {
            let name = string(i, "name");
            let on = current
                .as_ref()
                .and_then(|v| v.get(name)?.as_bool())
                .or_else(|| i.prop("defaultChecked")?.as_bool())
                .unwrap_or(false);
            map.insert(name.to_owned(), Json::Bool(on));
        }
        Json::Object(map)
    } else {
        let text = current
            .as_ref()
            .and_then(Json::as_str)
            .or_else(|| (control == Control::Radio).then(|| string(e, "defaultValue")))
            .unwrap_or_default();
        Json::String(text.to_owned())
    };
    Field {
        address,
        binding,
        value,
        rules: e.prop("rules").map(json_value).unwrap_or_default(),
        error: None,
        control,
        options,
    }
}

fn finite(v: &Value) -> Option<f64> {
    v.as_f64().filter(|f| f.abs() <= 1e30)
}

fn series_fit(e: &Element) -> bool {
    let n = e
        .prop("labels")
        .and_then(Value::as_array)
        .map_or(0, <[Value]>::len);
    n <= 512
        && items(e, "series").all(|series| {
            series
                .prop("values")
                .and_then(Value::as_array)
                .is_some_and(|a| {
                    a.len() == n && a.iter().all(|v| v.is_null() || finite(v).is_some())
                })
        })
}

fn slices_fit(e: &Element) -> bool {
    let len = |name| e.prop(name).and_then(Value::as_array).map(<[Value]>::len);
    let values = e
        .prop("values")
        .and_then(Value::as_array)
        .unwrap_or_default();
    len("labels").is_some_and(|n| n <= 512)
        && len("labels") == len("values")
        && values.iter().all(|v| finite(v).is_some_and(|f| f >= 0.))
}
