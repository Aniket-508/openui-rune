use super::*;
use crate::mount::Control;
use crate::tools::{Run, ToolCall};
use openui::ActionStep;
use std::time::Instant;
use url::Url;

pub(super) struct Plan {
    scope: Option<String>,
    steps: std::vec::IntoIter<ActionStep>,
}

impl RenderSession {
    pub fn configure_tools(&mut self, names: impl IntoIterator<Item = impl Into<String>>) {
        self.waiting.clear();
        self.inputs.clear_tool_results();
        self.tools.configure(names);
        if self.phase == Phase::Finished {
            self.refresh();
        }
    }
    pub fn drain_tools(&mut self) -> Vec<ToolCall> {
        self.tools.drain()
    }
    pub fn tool_status(&self) -> Json {
        self.tools.status()
    }
    /// Report one authorized tool result. Late replies from replaced programs are ignored.
    #[must_use]
    pub fn complete_tool(&mut self, id: u64, result: Result<Json, String>) -> bool {
        if self.phase != Phase::Finished {
            return false;
        }
        let Some(ok) = self.tools.complete(id, result, &self.doc, &mut self.inputs) else {
            return false;
        };
        self.refresh();
        if let Some(plan) = self.waiting.remove(&id)
            && ok
            && self.active()
        {
            self.execute(plan);
        }
        true
    }
    /// Advance refresh timers from the host's poll loop, never from view construction.
    pub fn tick(&mut self, now: Instant) {
        if self.phase == Phase::Finished {
            self.tools.tick(now, &self.doc, &mut self.inputs);
            self.report();
        }
    }
    /// Set an active text, select or radio field by OpenUI statement name.
    /// For repeated occurrences use the native control.
    #[must_use]
    pub fn edit(&mut self, statement: &str, text: &str) -> bool {
        let Some(&key) = self.mount.statements.get(statement) else {
            return false;
        };
        self.edit_at(key, text)
    }
    /// Check or uncheck one item of a CheckBoxGroup or SwitchGroup by statement name.
    #[must_use]
    pub fn set_checked(&mut self, statement: &str, item: &str, checked: bool) -> bool {
        let Some(&key) = self.mount.statements.get(statement) else {
            return false;
        };
        self.check_at(key, item, checked)
    }
    pub(crate) fn edit_at(&mut self, key: Key, text: &str) -> bool {
        if !self.active() || text.len() > MAX_SOURCE {
            return false;
        }
        let Some(field) = self.mount.fields.get(&key) else {
            return false;
        };
        let choice = matches!(field.control, Control::Select | Control::Radio);
        if field.control.toggles() || (choice && !field.options.iter().any(|v| v == text)) {
            return false;
        }
        self.store(key, Json::String(text.to_owned()));
        true
    }
    pub(crate) fn check_at(&mut self, key: Key, item: &str, checked: bool) -> bool {
        let Some(field) = self.mount.fields.get(&key) else {
            return false;
        };
        if !self.active() || !field.control.toggles() || !field.options.iter().any(|v| v == item) {
            return false;
        }
        let mut value = field.value.clone();
        value[item] = Json::Bool(checked);
        self.store(key, value);
        true
    }
    fn store(&mut self, key: Key, value: Json) {
        let field = &self.mount.fields[&key];
        if let Some(name) = &field.binding {
            self.inputs.set_state(name, runtime_value(&value));
        } else {
            self.edits.insert(field.address.clone(), value);
        }
        self.refresh();
    }
    #[must_use]
    pub fn press(&mut self, statement: &str) -> bool {
        let Some(&key) = self.mount.statements.get(statement) else {
            return false;
        };
        if !self.mount.buttons.contains_key(&key) || self.phase != Phase::Finished {
            return false;
        }
        self.press_at(key);
        true
    }
    pub(crate) fn submit_from(&mut self, key: Key) -> Option<String> {
        let scope = self.mount.fields.get(&key)?.address.scope.as_ref()?;
        let button = self
            .mount
            .buttons
            .iter()
            .find(|(_, b)| b.validates && b.scope.as_ref() == Some(scope))?
            .0;
        self.press_at(*button)
    }
    /// Run a pressable's action. Returns the first invalid field's widget to focus.
    pub(crate) fn press_at(&mut self, key: Key) -> Option<String> {
        if self.phase != Phase::Finished {
            return None;
        }
        let button = self.mount.buttons.get(&key)?;
        let steps = button.steps.as_ref()?;
        if button.validates {
            let mut invalid = false;
            let mut focus = None;
            for (&id, field) in &mut self.mount.fields {
                if field.address.scope != button.scope {
                    continue;
                }
                field.validate();
                if field.error.is_some() && !invalid {
                    invalid = true;
                    focus = field.focus(id);
                }
            }
            if invalid {
                return focus;
            }
        }
        let plan = Plan {
            scope: button.scope.clone(),
            steps: steps.clone().into_iter(),
        };
        self.action_issue = None;
        self.execute(plan);
        None
    }
    fn execute(&mut self, mut plan: Plan) {
        while let Some(step) = plan.steps.next() {
            match step {
                ActionStep::Set { target, value } => {
                    let v = self.doc.resolve(&value, &self.inputs);
                    self.inputs.set_state(target, v);
                    self.refresh();
                }
                ActionStep::Reset { targets } => {
                    for name in targets {
                        let v = self
                            .doc
                            .state_defaults()
                            .find(|(n, _)| *n == name)
                            .map(|(_, v)| v.clone())
                            .unwrap_or(Value::Null);
                        self.inputs.set_state(name, v);
                    }
                    self.refresh();
                }
                ActionStep::Run { statement, .. } => {
                    let outcome = self.tools.run(&statement, &self.doc, &mut self.inputs);
                    self.refresh();
                    match outcome {
                        Run::Await(id) => {
                            if self.active() {
                                self.waiting.insert(id, plan);
                            }
                            return;
                        }
                        Run::Stop => return,
                        Run::Continue => {}
                    }
                }
                ActionStep::ToAssistant { message, context } => {
                    let params = context
                        .as_ref()
                        .map_or_else(|| json!({}), |v| json!({"context":json_value(v)}));
                    self.emit(&plan, "continue_conversation", message, params);
                }
                ActionStep::OpenUrl { url } => {
                    if Url::parse(&url).is_ok_and(|u| {
                        matches!(u.scheme(), "https" | "http")
                            && u.has_host()
                            && u.username().is_empty()
                            && u.password().is_none()
                    }) {
                        self.emit(&plan, "open_url", String::new(), json!({"url":url}));
                    } else {
                        self.action_issue = Some(Issue::new(
                            "unsafe-url",
                            "Only HTTP(S) links without credentials are allowed",
                        ));
                    }
                }
                ActionStep::Custom { name, params } => self.emit(
                    &plan,
                    &name,
                    String::new(),
                    json_value(&Value::from(params)),
                ),
                _ => continue,
            }
            if !self.active() {
                return;
            }
        }
        self.report();
    }
    fn emit(&mut self, plan: &Plan, kind: &str, message: String, params: Json) {
        if self.events.len() >= 128 {
            self.action_issue = Some(Issue::new("limit-exceeded", "Host event queue is full"));
            return;
        }
        self.events.push(HostEvent {
            kind: kind.into(),
            human_friendly_message: message,
            params,
            form_name: plan.scope.clone(),
            form_state: self.snapshot(plan.scope.as_deref()),
        });
    }
    pub(super) fn snapshot(&self, scope: Option<&str>) -> Json {
        let mut data = json!({});
        if scope.is_none() {
            for (name, default) in self.doc.state_defaults() {
                data[name] = json_value(self.inputs.state(name).unwrap_or(default));
            }
            for (name, v) in self.inputs.states() {
                if data.get(name).is_none() {
                    data[name] = json_value(v);
                }
            }
        }
        for field in self
            .mount
            .fields
            .values()
            .filter(|f| f.address.scope.as_deref() == scope)
        {
            data[&field.address.name] =
                json!({"value": field.value, "componentType": field.control.component_type()});
        }
        if let Some(name) = scope {
            json!({(name):data})
        } else {
            data
        }
    }
}
