use super::*;
use crate::mount::Control;
use crate::tools::ToolCall;
use openui_lang::runtime::ToolError;

impl RenderSession {
    /// Authorize exactly these tool names (case-sensitive). A finished reply
    /// fetches its queries again; pending replies and suspended plans are dropped.
    pub fn configure_tools(&mut self, names: impl IntoIterator<Item = impl Into<String>>) {
        self.tools.configure(names);
        if self.phase == Phase::Finished {
            let parsed = self.runtime.parsed().clone();
            self.reset_runtime(true);
            self.set_program(parsed);
            self.refresh();
        }
    }
    pub fn drain_tools(&mut self) -> Vec<ToolCall> {
        self.tools.drain()
    }
    /// Fetch metadata is for the host alone, never part of language inputs.
    pub fn tool_status(&self) -> Json {
        let mut loading = Vec::new();
        let mut refetching = Vec::new();
        for query in &self.runtime.parsed().queries {
            let (busy, _) = self.runtime.query_status(&query.id);
            if busy {
                loading.push(query.id.as_str());
                if self.runtime.read_at(&query.id).is_some() {
                    refetching.push(query.id.as_str());
                }
            }
        }
        json!({
            "__openui_loading": loading,
            "__openui_refetching": refetching,
            "__openui_errors": self.tools.diagnostics().collect::<Vec<_>>(),
        })
    }
    /// Report one authorized tool result. Late replies from replaced programs are ignored.
    #[must_use]
    pub fn complete_tool(&mut self, id: u64, result: Result<Json, String>) -> bool {
        if self.phase != Phase::Finished {
            return false;
        }
        let Some(fetch) = self.tools.complete(id, &result) else {
            return false;
        };
        let result = match result {
            Ok(data) => Ok(Value::from_json(&data)),
            Err(message) => Err(ToolError::Failed(message)),
        };
        let now = self.clock();
        let effects = self.runtime.deliver(fetch, result, now);
        self.run(effects);
        self.refresh();
        true
    }
    /// Advance refresh timers from the host's poll loop, never from view construction.
    pub fn tick(&mut self, now: Instant) {
        if self.phase == Phase::Finished {
            let epoch = self.clock.map_or(now, |(epoch, _)| epoch);
            self.clock = Some((epoch, now));
            let effects = self.runtime.tick(self.clock());
            self.run(effects);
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
        self.store(key, Value::Str(text.to_owned()));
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
        self.store(key, Value::from_json(&value));
        true
    }
    /// A bound field writes its `$variable`; any other writes its form field.
    fn store(&mut self, key: Key, value: Value) {
        let field = &self.mount.fields[&key];
        let effects = match &field.binding {
            Some(name) => self.runtime.write(name, value),
            None => self.runtime.set_field(
                field.address.scope.as_deref(),
                field.control.component_type(),
                &field.address.name,
                value,
            ),
        };
        self.run(effects);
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
        let plan = button.plan.as_ref()?;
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
        self.action_issue = None;
        let effects = self
            .runtime
            .act(&button.label, button.scope.as_deref(), Some(plan));
        self.run(effects);
        self.refresh();
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::MAX_PENDING;
    use std::time::Duration;

    fn session(tools: &[&str], source: &str) -> RenderSession {
        let mut s = RenderSession::default();
        s.configure_tools(tools.iter().copied());
        assert!(s.replace(source));
        s
    }

    fn only(s: &mut RenderSession) -> ToolCall {
        let [call]: [ToolCall; 1] = s.drain_tools().try_into().unwrap();
        call
    }

    /// Every `text` prop in the rendered tree, in order.
    fn texts(s: &RenderSession) -> Vec<String> {
        fn walk(v: &Value, out: &mut Vec<String>) {
            match v {
                Value::Element(e) => {
                    if let Some(Value::Str(t)) = e.props.get("text") {
                        out.push(t.clone());
                    }
                    e.props.values().for_each(|p| walk(p, out));
                }
                Value::List(items) => items.iter().for_each(|i| walk(i, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        if let Some(e) = &s.tree {
            walk(&Value::Element(Box::new(e.clone())), &mut out);
        }
        out
    }

    #[test]
    fn streaming_and_case_sensitive_authorization_gate_effects() {
        let mut s = RenderSession::default();
        s.configure_tools(["read", "Save"]);
        let id = s.begin();
        assert!(s.push(
            id,
            "root = Stack([b, status])\nb = Button(\"go\", @Run(save))\nstatus = TextContent(save.status)\nitems = Query(\"read\", {}, [])\nsave = Mutation(\"save\", {})\n",
        ));
        assert!(!s.press("b"));
        assert!(s.drain_tools().is_empty());
        assert!(s.finish(id));
        assert_eq!(only(&mut s).tool, "read");
        assert_eq!(texts(&s), ["idle"]);
        assert!(s.press("b"));
        assert!(s.drain_tools().is_empty());
        let error = s
            .diagnostics()
            .iter()
            .find(|i| i.source == "mutation")
            .unwrap();
        assert_eq!(error.code, "tool-not-found");
        assert_eq!(error.tool_name.as_deref(), Some("save"));
        assert!(error.hint.as_deref().unwrap().contains("Save"));
        assert_eq!(texts(&s), ["error"]);
    }

    #[test]
    fn a_query_waits_for_the_results_it_reads() {
        let mut s = session(
            &["user", "fetch"],
            "root = Stack([])\nchild = Query(\"fetch\", {city: account.address.city}, {})\naccount = Query(\"user\", {}, {})",
        );
        let account = only(&mut s);
        assert_eq!(account.tool, "user");
        assert_eq!(s.tool_status()["__openui_loading"], json!(["account"]));
        assert!(s.complete_tool(account.id, Ok(json!({"address": {"city": "Oslo"}}))));
        let child = only(&mut s);
        assert_eq!(
            (child.tool.as_str(), child.args),
            ("fetch", json!({"city": "Oslo"}))
        );
    }

    #[test]
    fn a_new_fetch_supersedes_the_pending_one() {
        let mut s = session(
            &["config"],
            "root = Stack([f])\nf = Input(\"key\", null, null, null, $key)\nsource = Query(\"config\", {key: $key}, null)",
        );
        let first = only(&mut s);
        assert!(s.edit("f", "a"));
        let second = only(&mut s);
        assert_eq!(second.args, json!({"key": "a"}));
        assert!(!s.complete_tool(first.id, Ok(json!("stale"))));
        // Undrained calls are replaced before the host sees them.
        assert!(s.edit("f", "b"));
        assert!(s.edit("f", "c"));
        assert_eq!(only(&mut s).args, json!({"key": "c"}));
        assert!(!s.complete_tool(second.id, Ok(json!("stale"))));
    }

    #[test]
    fn the_pending_limit_defers_calls_until_one_completes() {
        let mut source = String::from("root = Stack([])\n");
        for i in 0..=MAX_PENDING {
            source.push_str(&format!("q{i} = Query(\"read\", {{}}, {{}})\n"));
        }
        let mut s = session(&["read"], &source);
        let batch = s.drain_tools();
        assert_eq!(batch.len(), MAX_PENDING);
        assert!(s.complete_tool(batch[0].id, Ok(Json::Null)));
        assert_eq!(only(&mut s).statement, format!("q{MAX_PENDING}"));
    }

    #[test]
    fn timed_refresh_keeps_previous_data_until_success() {
        let mut s = session(
            &["poll"],
            "root = Stack([TextContent(q)])\nq = Query(\"poll\", {}, \"none\", 2)",
        );
        let start = Instant::now();
        s.tick(start);
        let first = only(&mut s);
        assert!(s.complete_tool(first.id, Ok(json!("old"))));
        assert_eq!(texts(&s), ["old"]);
        s.tick(start + Duration::from_secs(1));
        assert!(s.drain_tools().is_empty());
        s.tick(start + Duration::from_secs(2));
        let refresh = only(&mut s);
        // Never two timer-driven fetches of one query at once.
        s.tick(start + Duration::from_secs(7));
        assert!(s.drain_tools().is_empty());
        assert!(s.complete_tool(refresh.id, Err("offline".into())));
        assert_eq!(texts(&s), ["old"]);
        assert_eq!(s.tool_status()["__openui_errors"][0]["code"], "tool-error");
        s.tick(start + Duration::from_secs(9));
        let retry = only(&mut s);
        // A replaced reply ignores late results.
        assert!(s.replace(s.source().to_owned().as_str()));
        assert!(!s.complete_tool(retry.id, Ok(json!("wrong mount"))));
        let active = only(&mut s);
        assert!(s.complete_tool(active.id, Ok(json!("new"))));
        assert_eq!(texts(&s), ["new"]);
    }

    #[test]
    fn mutations_are_late_bound_exclusive_and_only_success_resumes() {
        let mut s = session(
            &["create"],
            "root = Stack([f, b])\n$title = \"default\"\nf = Input(\"t\", null, null, null, $title)\nb = Button(\"Save\", Action([@Run(save), @ToAssistant(\"saved\")]))\nsave = Mutation(\"create\", {title: $title})",
        );
        assert!(s.drain_tools().is_empty());
        assert!(s.edit("f", "edited"));
        assert!(s.press("b"));
        assert!(s.press("b"));
        let call = only(&mut s);
        assert_eq!(call.args, json!({"title": "edited"}));
        assert!(s.complete_tool(call.id, Err("denied".into())));
        assert!(s.drain_events().is_empty());
        let error = s
            .diagnostics()
            .iter()
            .find(|i| i.source == "mutation")
            .unwrap();
        assert_eq!(
            (error.code, error.message.as_str()),
            ("tool-error", "denied")
        );
        assert!(!s.complete_tool(call.id, Ok(Json::Null)));
        assert!(s.press("b"));
        let retry = only(&mut s);
        assert!(s.complete_tool(retry.id, Ok(json!(false))));
        assert_eq!(s.drain_events()[0].human_friendly_message, "saved");
        assert!(s.diagnostics().is_empty(), "{:?}", s.diagnostics());
    }
}
