use super::*;
use crate::mount::Control;
use crate::tools::ToolCall;
use openui_lang::{Plan, Step, runtime::ToolError};

/// Whether an action started. A dispatched mutation can still fail asynchronously.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PressOutcome {
    Executed,
    Disabled,
    Invalid { field: String },
    NotFound,
}

pub(super) struct Continuation {
    scope: Option<String>,
    steps: std::vec::IntoIter<Step>,
}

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
    /// Timed queries schedule from the latest [`Self::tick`]. Tick at the start
    /// of each poll, including when a result arrives between scheduled wakeups.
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
        let success = result.is_ok();
        let effects = self.runtime.deliver(fetch, result, now);
        self.run(effects);
        if let Some(plan) = self.continuations.remove(&fetch)
            && success
        {
            self.run_plan(plan, true);
        }
        self.refresh();
        true
    }
    /// Next refresh or timer recheck on the host clock. Call `tick` to establish its epoch.
    pub fn next_wake(&self) -> Option<Instant> {
        let (epoch, now) = self.clock?;
        let deadline = epoch.checked_add(std::time::Duration::from_millis(self.wake_ms?))?;
        // A pending manual refetch can mask every later deadline in the runtime's
        // single Wake. Recheck on a frame boundary rather than spinning or sleeping forever.
        if deadline <= now {
            now.checked_add(std::time::Duration::from_millis(16))
        } else {
            Some(deadline)
        }
    }
    /// Advance refresh timers from the host's poll loop, never from view construction.
    pub fn tick(&mut self, now: Instant) {
        if self.phase == Phase::Finished {
            let epoch = self.clock.map_or(now, |(epoch, _)| epoch);
            self.clock = Some((epoch, now));
            self.wake_ms = None;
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
        // Compatibility: true means the finished page recognized this button.
        self.phase == Phase::Finished && self.try_press(statement) != PressOutcome::NotFound
    }
    /// Press by statement, distinguishing a blocked action from a dispatched one.
    #[must_use]
    pub fn try_press(&mut self, statement: &str) -> PressOutcome {
        let Some(&key) = self.mount.statements.get(statement) else {
            return PressOutcome::NotFound;
        };
        self.dispatch(key).0
    }
    #[cfg(feature = "native")]
    pub(crate) fn submit_from(&mut self, key: Key) -> Option<String> {
        let scope = self.mount.fields.get(&key)?.address.scope.as_ref()?;
        let button = self
            .mount
            .buttons
            .iter()
            .find(|(key, b)| {
                !self.mount.fields.contains_key(*key)
                    && b.validates
                    && b.scope.as_ref() == Some(scope)
                    && self.enabled(**key)
            })?
            .0;
        self.press_at(*button)
    }
    /// Run a pressable's action. Returns the first invalid field's widget to focus.
    #[cfg(feature = "native")]
    pub(crate) fn press_at(&mut self, key: Key) -> Option<String> {
        self.dispatch(key).1
    }
    pub(crate) fn enabled(&self, key: Key) -> bool {
        self.phase == Phase::Finished && self.mount.buttons.get(&key)
            .and_then(|button| button.plan.as_ref())
            .is_some_and(|plan| !plan.steps.is_empty() && !plan.steps.iter().any(|step| {
                matches!(step, Step::Run { statement, mutation: true } if self.tools.running(statement))
            }))
    }
    pub(crate) fn dispatch(&mut self, key: Key) -> (PressOutcome, Option<String>) {
        let Some(button) = self.mount.buttons.get(&key) else {
            return (PressOutcome::NotFound, None);
        };
        if !self.enabled(key) {
            return (PressOutcome::Disabled, None);
        }
        let plan = button.plan.as_ref().expect("enabled button has a plan");
        let own_field = self.mount.fields.contains_key(&key);
        if button.validates || own_field {
            let mut invalid = None;
            for (&id, field) in &mut self.mount.fields {
                let in_scope = button.validates && field.address.scope == button.scope;
                if !in_scope && id != key {
                    continue;
                }
                field.validate();
                if field.error.is_some() && invalid.is_none() {
                    invalid = Some((
                        PressOutcome::Invalid {
                            field: field.address.name.clone(),
                        },
                        field.focus(id),
                    ));
                }
            }
            if let Some(result) = invalid {
                return result;
            }
        }
        self.action_issue = None;
        self.run_plan(
            Continuation {
                scope: button.scope.clone(),
                steps: plan.steps.clone().into_iter(),
            },
            false,
        );
        self.refresh();
        (PressOutcome::Executed, None)
    }

    // openui-lang 0.1 has one suspended plan per runtime. Own the remaining
    // steps per fetch, and emit each event before the next step can reset state.
    fn run_plan(&mut self, mut plan: Continuation, mut fields_changed: bool) {
        while let Some(step) = plan.steps.next() {
            let mutation = matches!(step, Step::Run { mutation: true, .. });
            // A state write or a completed mutation can change conditional form fields.
            if matches!(
                step,
                Step::Set { .. } | Step::Reset { .. } | Step::Run { .. }
            ) {
                fields_changed = true;
            } else if fields_changed && plan.scope.is_some() {
                self.refresh();
                fields_changed = false;
            }
            let effects =
                self.runtime
                    .act("", plan.scope.as_deref(), Some(&Plan { steps: vec![step] }));
            if mutation {
                if let Some(Effect::Fetch {
                    id, mutation: true, ..
                }) = effects.first()
                    && plan.steps.len() != 0
                {
                    self.continuations.insert(*id, plan);
                }
                self.run(effects);
                return;
            }
            self.run(effects);
        }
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
    fn overflow_is_reported_and_the_backlog_stays_bounded() {
        let mut source = String::from("root = Stack([])\n");
        let limit = MAX_PENDING + crate::tools::MAX_DEFERRED;
        for i in 0..=limit {
            source.push_str(&format!("q{i} = Query(\"read\", {{}}, {{}})\n"));
        }
        let mut s = session(&["read"], &source);
        assert!(s.diagnostics().iter().any(|i| i.code == "limit-exceeded"));
        let calls = s.drain_tools();
        assert_eq!(calls.len(), MAX_PENDING);
        for call in calls {
            assert!(s.complete_tool(call.id, Ok(Json::Null)));
        }
        assert_eq!(s.drain_tools().len(), crate::tools::MAX_DEFERRED);
    }

    #[test]
    fn timed_query_schedules_from_the_completion_poll() {
        let mut s = session(
            &["poll"],
            "root = Stack([])\na = Query(\"poll\", {}, \"none\", 2)",
        );
        let start = Instant::now();
        s.tick(start);
        let first = only(&mut s);
        let completed = start + Duration::from_secs(10);
        s.tick(completed);
        assert!(s.complete_tool(first.id, Ok(Json::Null)));
        assert_eq!(s.next_wake(), Some(completed + Duration::from_secs(2)));
    }

    #[test]
    fn pending_manual_refetch_does_not_hide_another_timer() {
        let mut s = session(
            &["poll"],
            r#"root = Stack([again])
again = Button("Refresh", @Run(a))
a = Query("poll", {}, "none", 1)
b = Query("poll", {}, "none", 2)"#,
        );
        let start = Instant::now();
        s.tick(start);
        for call in s.drain_tools() {
            assert!(s.complete_tool(call.id, Ok(Json::Null)));
        }
        assert_eq!(s.try_press("again"), PressOutcome::Executed);
        assert_eq!(only(&mut s).statement, "a");
        s.tick(start + Duration::from_secs(1));
        let mut now = start + Duration::from_secs(1);
        while now < start + Duration::from_secs(2) {
            let next = s.next_wake().expect("b still has a timer");
            assert!(next > now && next <= start + Duration::from_millis(2020));
            s.tick(next);
            now = next;
        }
        assert_eq!(only(&mut s).statement, "b");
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
        assert_eq!(s.next_wake(), Some(start + Duration::from_secs(2)));
        assert_eq!(texts(&s), ["old"]);
        s.tick(start + Duration::from_secs(1));
        assert!(s.drain_tools().is_empty());
        s.tick(start + Duration::from_secs(2));
        let refresh = only(&mut s);
        assert_eq!(s.next_wake(), None);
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
        assert_eq!(s.next_wake(), None);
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
