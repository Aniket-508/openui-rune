use crate::{Issue, catalog::Kind, json_value, validation};
use indexmap::IndexMap;
use openui::{ActionPlan, Element, Value};
use serde_json::Value as Json;
use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
};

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
    e.statement().or_else(|| match e.component() {
        "Input" | "Select" | "Form" => Some(string(e, "name")),
        "FormControl" => Some(string(e.prop("input")?.as_element()?, "name")),
        "TabItem" => Some(string(e, "value")),
        _ => None,
    })
}

/// A borrowed occurrence. Repeated references share values but not native controls.
#[derive(Clone, Copy)]
pub(crate) struct Node<'a> {
    pub key: Key,
    pub e: &'a Element,
    revision: u64,
}
impl<'a> Node<'a> {
    pub fn root(parent: Key, e: &'a Element, revision: u64) -> Self {
        Self {
            key: parent.child((e.component(), identity(e))),
            e,
            revision,
        }
    }
    pub fn children(self, slot: &'static str) -> impl Iterator<Item = Self> {
        let mut counts = HashMap::new();
        // If anonymous siblings share a kind, no occurrence has a stable
        // discriminator. Remount all of them rather than lending the first one's focus.
        let mut anonymous = HashMap::new();
        for e in items(self.e, slot).filter(|e| identity(e).is_none()) {
            *anonymous.entry(e.component()).or_insert(0usize) += 1;
        }
        items(self.e, slot).map(move |e| {
            let id = (e.component(), identity(e));
            let count = counts.entry(id).or_insert(0usize);
            let ordinal = *count;
            *count += 1;
            let ambiguous = id.1.is_none() && anonymous[&id.0] > 1;
            let key =
                self.key
                    .child((slot, id, ordinal, if ambiguous { self.revision } else { 0 }));
            Self {
                key,
                e,
                revision: self.revision,
            }
        })
    }
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(crate) struct Address {
    pub scope: Option<String>,
    pub name: String,
}
pub(crate) struct Field {
    pub address: Address,
    pub binding: Option<String>,
    pub value: String,
    pub rules: Json,
    pub error: Option<String>,
    pub select: bool,
    pub options: Vec<String>,
}
impl Field {
    pub fn validate(&mut self) {
        self.error = validation::validate(&Json::String(self.value.clone()), &self.rules);
    }
}
pub(crate) struct Button {
    pub scope: Option<String>,
    pub submit: bool,
    pub action: Option<ActionPlan>,
}
#[derive(Default)]
pub(crate) struct Mount {
    pub fields: IndexMap<Key, Field>,
    pub buttons: IndexMap<Key, Button>,
    pub tabs: HashMap<Key, String>,
    pub tables: HashSet<Key>,
    pub statements: HashMap<String, Key>,
    pub issues: Vec<Issue>,
    pub hidden: HashSet<Key>,
    count: usize,
    form_buttons: HashSet<String>,
}

impl Mount {
    pub fn build(
        root: Option<Node<'_>>,
        previous: &Mount,
        edits: &HashMap<Address, String>,
        strict: bool,
    ) -> Result<Self, Issue> {
        let mut mounted = Self::default();
        if let Some(node) = root {
            mounted.visit(node, None, previous, edits, strict)?;
        }
        Ok(mounted)
    }
    fn visit(
        &mut self,
        node: Node,
        scope: Option<&str>,
        previous: &Mount,
        edits: &HashMap<Address, String>,
        strict: bool,
    ) -> Result<(), Issue> {
        let Node { key, e, .. } = node;
        self.count += 1;
        if self.count > 4096 {
            return Err(Issue::new("limit-exceeded", "Too many mounted components"));
        }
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
                let first = scope.is_some_and(|s| self.form_buttons.insert(s.into()));
                let submit = match string(e, "type") {
                    "submit" => true,
                    "button" => false,
                    _ => first,
                };
                let action = e
                    .prop("action")
                    .or_else(|| e.prop("share"))
                    .and_then(Value::as_action)
                    .cloned();
                self.buttons.insert(
                    key,
                    Button {
                        scope: scope.map(str::to_owned),
                        submit,
                        action,
                    },
                );
                &[]
            }
            Some(Kind::Input | Kind::Select) => {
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
                let value = if binding.is_none() {
                    edits.get(&address).cloned()
                } else {
                    None
                }
                .unwrap_or_else(|| string(e, "value").into());
                let select = e.component() == "Select";
                let mut field = Field {
                    address,
                    binding,
                    value,
                    select,
                    options: vec![],
                    rules: e.prop("rules").map(json_value).unwrap_or_default(),
                    error: None,
                };
                if select {
                    field.options = items(e, "items")
                        .filter(|i| i.component() == "SelectItem")
                        .map(|i| string(i, "value").to_owned())
                        .collect();
                }
                if previous
                    .fields
                    .get(&key)
                    .is_some_and(|old| old.error.is_some())
                {
                    field.validate();
                }
                self.fields.insert(key, field);
                &["items"]
            }
            Some(Kind::Tabs) => {
                let choices = || {
                    items(e, "items")
                        .filter(|t| t.component() == "TabItem")
                        .map(|t| string(t, "value"))
                };
                if let Some(value) = previous
                    .tabs
                    .get(&key)
                    .filter(|s| choices().any(|v| v == s.as_str()))
                    .map(String::as_str)
                    .or_else(|| choices().next())
                {
                    self.tabs.insert(key, value.into());
                }
                &["items"]
            }
            Some(Kind::TabItem) => &["content"],
            Some(Kind::Table) => {
                self.tables.insert(key);
                &["columns"]
            }
            Some(Kind::BarChart) => {
                let n = e
                    .prop("labels")
                    .and_then(Value::as_array)
                    .map_or(0, <[Value]>::len);
                let valid = items(e, "series").all(|series| {
                    series
                        .prop("values")
                        .and_then(Value::as_array)
                        .is_some_and(|a| {
                            a.len() == n
                                && a.iter()
                                    .all(|v| v.as_f64().is_some_and(|f| f.abs() <= 1e30))
                        })
                });
                if !valid || n > 512 {
                    self.reject(
                        node,
                        "Chart requires up to 512 labels and matching finite series",
                    );
                }
                &["series"]
            }
            _ => &[],
        };
        for &slot in slots {
            for child in node.children(slot) {
                if strict
                    && !kind
                        .zip(Kind::from_name(child.e.component()))
                        .is_some_and(|(p, c)| p.accepts(slot, c))
                {
                    self.reject(child, "Component not allowed in this slot");
                    continue;
                }
                if e.component() == "Tabs"
                    && self
                        .tabs
                        .get(&key)
                        .is_none_or(|v| v != string(child.e, "value"))
                {
                    continue;
                }
                self.visit(child, scope, previous, edits, strict)?;
            }
        }
        Ok(())
    }
    fn reject(&mut self, node: Node, message: &str) {
        self.hidden.insert(node.key);
        let mut issue = Issue::new("type-mismatch", message);
        issue.statement_id = node.e.statement().map(str::to_owned);
        issue.component = Some(node.e.component().into());
        self.issues.push(issue);
    }
}
