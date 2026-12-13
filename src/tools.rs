//! Per-mount, host-driven tool effects. No tasks or timers outlive the session.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use openui::{Document, Inputs, Limits, StatementKind, ToolRequest, Value};
use serde::Serialize;
use serde_json::{Value as Json, json};

use crate::{json_value, runtime_value};

// The host may have drained a call without completing it. Count both cases.
const MAX_PENDING: usize = 128;
// Only the opaque token allocator is shared. A reply from a previous mount
// must never match a new session, even for the same program and arguments.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// A single authorized request. Deliver the outcome using this exact id.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ToolCall {
    pub id: u64,
    pub statement: String,
    pub tool: String,
    pub args: Json,
    pub mutation: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolDiagnostic {
    pub source: &'static str,
    pub code: &'static str,
    #[serde(rename = "statementId")]
    pub statement: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// Only a mutation may suspend the remainder of an action plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    Continue,
    Await(u64),
    Stop,
}

struct Query {
    name: Arc<str>,
    // Snapshot the actual reads, not the evaluated args: e.g. $n * 0
    // must still trigger a new request when $n changes.
    states: Vec<Value>,
    observed: u64,
    // Id of the last call that changed the result. Zero means no result,
    // which is distinct from a successful result of null.
    changed: u64,
    in_flight: Option<u64>,
    refresh_at: Option<Instant>,
    dirty: bool,
    ready: bool,
    loading: bool,
}

impl Query {
    fn new(name: Arc<str>) -> Self {
        Self {
            name,
            states: Vec::new(),
            observed: 0,
            changed: 0,
            in_flight: None,
            refresh_at: None,
            dirty: true,
            ready: false,
            loading: false,
        }
    }
}

// Evaluation shares arrays and strings by reference. A small runtime value
// can otherwise expand into an arbitrarily large host JSON document.
fn fits_payload(value: &Value, budget: &mut Limits, depth: usize) -> bool {
    if depth > budget.max_depth || budget.max_nodes == 0 {
        return false;
    }
    budget.max_nodes -= 1;
    let charge = |budget: &mut Limits, text: &str| {
        let Some(remaining) = budget.max_string_bytes.checked_sub(text.len()) else {
            return false;
        };
        budget.max_string_bytes = remaining;
        true
    };
    match value {
        Value::String(text) => charge(budget, text),
        Value::Array(items) => items.iter().all(|v| fits_payload(v, budget, depth + 1)),
        Value::Object(map) => map
            .iter()
            .all(|(k, v)| charge(budget, k) && fits_payload(v, budget, depth + 1)),
        Value::Number(n) => n.is_finite(),
        Value::Bool(_) | Value::Null => true,
        Value::Element(_) | Value::Action(_) => false,
    }
}

fn same_state(previous: &Value, current: &Value) -> bool {
    match (previous, current) {
        (Value::Array(a), Value::Array(b)) if Arc::ptr_eq(a, b) => true,
        (Value::Object(a), Value::Object(b)) if Arc::ptr_eq(a, b) => true,
        (Value::Number(a), Value::Number(b)) if a.is_nan() && b.is_nan() => true,
        _ => previous == current,
    }
}

struct Pending {
    statement: String,
    tool: String,
    query: Option<usize>,
}

#[derive(Default)]
struct Requests {
    allowlist: BTreeSet<String>,
    pending: HashMap<u64, Pending>,
    queue: Vec<ToolCall>,
    errors: BTreeMap<String, ToolDiagnostic>,
}

impl Requests {
    fn submit(
        &mut self,
        statement: &str,
        query: Option<usize>,
        request: Option<&ToolRequest>,
    ) -> Option<u64> {
        let source = if query.is_some() { "query" } else { "mutation" };
        let failure = match request {
            None => ("limit-exceeded", "Could not evaluate tool arguments"),
            Some(req) if !self.allowlist.contains(req.tool()) => {
                ("tool-not-found", "No authorized provider for this tool")
            }
            Some(_) if self.pending.len() >= MAX_PENDING => {
                ("limit-exceeded", "Too many outstanding tool calls")
            }
            Some(req) if !fits_payload(req.args(), &mut Limits::default(), 0) => {
                ("tool-error", "Tool arguments must be bounded JSON data")
            }
            Some(req) => {
                let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
                self.errors.remove(statement);
                self.pending.insert(
                    id,
                    Pending {
                        statement: statement.into(),
                        tool: req.tool().into(),
                        query,
                    },
                );
                self.queue.push(ToolCall {
                    id,
                    statement: statement.into(),
                    tool: req.tool().into(),
                    args: json_value(req.args()),
                    mutation: query.is_none(),
                });
                return Some(id);
            }
        };
        let hint = (failure.0 == "tool-not-found").then(|| {
            if self.allowlist.is_empty() {
                "Configure an authorized tool provider before running tools".into()
            } else {
                format!(
                    "Available tools: {}",
                    self.allowlist
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        });
        self.errors.insert(
            statement.into(),
            ToolDiagnostic {
                source,
                statement: statement.into(),
                tool_name: request.map(|req| req.tool().into()),
                code: failure.0,
                message: failure.1.into(),
                hint,
            },
        );
        None
    }
}

/// An empty allowlist denies every tool. Reset before switching documents;
/// clear the corresponding `Inputs` tool results and pending action tails too.
#[derive(Default)]
pub struct Tools {
    requests: Requests,
    queries: Vec<Query>,
    now: Option<Instant>,
}

impl Tools {
    /// Replace the exact, case-sensitive set of authorized tool names.
    pub fn configure(&mut self, allowlist: impl IntoIterator<Item = impl Into<String>>) {
        self.reset();
        self.requests.allowlist = allowlist.into_iter().map(Into::into).collect();
    }

    /// Detach replies and timers while retaining the host's policy.
    pub fn reset(&mut self) {
        let allowlist = std::mem::take(&mut self.requests.allowlist);
        *self = Self::default();
        self.requests.allowlist = allowlist;
    }

    pub fn sync(&mut self, doc: &Document, inputs: &mut Inputs) {
        self.schedule(doc, inputs, None);
    }

    fn schedule(&mut self, doc: &Document, inputs: &Inputs, force: Option<&str>) {
        if !doc.is_complete() || doc.query_schedule().is_empty() {
            return;
        }
        let graph = doc.query_dependencies();
        if self.queries.is_empty() {
            self.queries = graph
                .iter()
                .map(|node| Query::new(node.name.clone()))
                .collect();
        }
        let mut resolver = None;
        for &i in doc.query_schedule() {
            let node = &graph[i];
            if node.cyclic {
                continue;
            }
            // A reader never starts with defaults or stale parent data.
            // A parent refetch with an identical result does not invalidate
            // settled children. All parents settle before observing their
            // maximum revision, so no out-of-order completion can mask a change.
            let mut ready = true;
            let mut loading = false;
            let mut revision = 0;
            for &parent in &node.queries {
                let source = &self.queries[parent];
                ready &= source.ready;
                loading |= source.loading;
                revision = revision.max(source.changed);
            }
            let q = &mut self.queries[i];
            let name = q.name.as_ref();
            let values = || node.states.iter().map(|key| doc.state_value(inputs, key));
            q.dirty |= force == Some(name)
                || q.observed != revision
                || q.states
                    .iter()
                    .zip(values())
                    .any(|(prev, next)| !same_state(prev, next));
            if (!ready || q.dirty)
                && let Some(id) = q.in_flight.take()
            {
                self.requests.pending.remove(&id);
                q.dirty = true;
            }
            if ready && q.dirty && self.requests.pending.len() < MAX_PENDING {
                q.states.clear();
                q.states.extend(values().cloned());
                q.observed = revision;
                q.dirty = false;
                let resolve = resolver.get_or_insert_with(|| doc.query_resolver(inputs));
                let request = resolve(i);
                q.in_flight = self.requests.submit(name, Some(i), request.as_ref());
                q.refresh_at = request
                    .as_ref()
                    .filter(|_| q.in_flight.is_some())
                    .and_then(ToolRequest::refresh_seconds)
                    .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
                    .and_then(|interval| {
                        self.now.unwrap_or_else(Instant::now).checked_add(interval)
                    });
            }
            q.loading = loading || q.in_flight.is_some() || (ready && q.dirty);
            q.ready =
                ready && !q.loading && q.changed != 0 && !self.requests.errors.contains_key(name);
        }
        // Superseded requests that have not yet been drained never reach the host.
        self.requests
            .queue
            .retain(|call| self.requests.pending.contains_key(&call.id));
    }

    /// Drive due refreshes on the host's monotonic clock. Coalesce missed
    /// intervals and never overlap timer-driven fetches of the same query.
    pub fn tick(&mut self, now: Instant, doc: &Document, inputs: &mut Inputs) {
        self.now = Some(now);
        let mut due = false;
        for q in &mut self.queries {
            if q.in_flight.is_none() && q.refresh_at.is_some_and(|at| now >= at) {
                q.refresh_at = None;
                q.dirty = true;
                due = true;
            }
        }
        if due {
            self.sync(doc, inputs);
        }
    }

    /// Execute an @Run target. Query refreshes never stop the plan.
    pub fn run(&mut self, statement: &str, doc: &Document, inputs: &mut Inputs) -> Run {
        if !doc.is_complete() {
            return Run::Stop;
        }
        let kind = doc
            .statements()
            .iter()
            .find(|s| s.name() == statement)
            .map(|s| s.kind());
        match kind {
            Some(StatementKind::Query) => {
                self.schedule(doc, inputs, Some(statement));
                return Run::Continue;
            }
            Some(StatementKind::Mutation) => {}
            _ => return Run::Stop,
        }
        self.sync(doc, inputs);
        if self
            .requests
            .pending
            .values()
            .any(|p| p.statement == statement)
        {
            return Run::Stop;
        }
        let request = doc.request(statement, inputs);
        match self.requests.submit(statement, None, request.as_ref()) {
            Some(id) => {
                inputs
                    .set_mutation_result(statement, mutation("loading", Value::Null, Value::Null));
                Run::Await(id)
            }
            None => {
                let error = self.requests.errors[statement].message.as_str();
                inputs.set_mutation_result(statement, mutation("error", Value::Null, error.into()));
                Run::Stop
            }
        }
    }

    pub fn drain(&mut self) -> Vec<ToolCall> {
        std::mem::take(&mut self.requests.queue)
    }

    /// `None` ignores an obsolete or duplicate reply. Only `Some(true)`
    /// permits the caller to resume a plan suspended on this id.
    pub fn complete(
        &mut self,
        id: u64,
        result: Result<Json, String>,
        doc: &Document,
        inputs: &mut Inputs,
    ) -> Option<bool> {
        if !doc.is_complete() {
            return None;
        }
        if self.requests.pending.get(&id)?.query.is_some() {
            // Also catches edits made just before delivery, before the next render.
            self.sync(doc, inputs);
        }
        let Pending {
            statement,
            tool,
            query,
        } = self.requests.pending.remove(&id)?;
        let success = result.is_ok();
        if let Some(i) = query {
            self.queries[i].in_flight = None;
        }
        match result {
            Ok(data) => {
                let value = runtime_value(&data);
                if let Some(i) = query {
                    if inputs.query_result(&statement) != Some(&value) {
                        self.queries[i].changed = id;
                        inputs.set_query_result(statement, value);
                    }
                } else {
                    inputs.set_mutation_result(statement, mutation("success", value, Value::Null));
                }
            }
            Err(message) => {
                if query.is_none() {
                    inputs.set_mutation_result(
                        &statement,
                        mutation("error", Value::Null, message.as_str().into()),
                    );
                }
                self.requests.errors.insert(
                    statement.clone(),
                    ToolDiagnostic {
                        source: if query.is_some() { "query" } else { "mutation" },
                        statement,
                        tool_name: Some(tool),
                        code: "tool-error",
                        message,
                        hint: None,
                    },
                );
            }
        }
        self.sync(doc, inputs);
        Some(success)
    }

    pub fn diagnostics(&self) -> impl Iterator<Item = &ToolDiagnostic> {
        self.requests.errors.values()
    }

    /// Fetch metadata is for the host alone, never part of language inputs.
    pub fn status(&self) -> Json {
        let mut loading = Vec::new();
        let mut refetching = Vec::new();
        for q in &self.queries {
            if q.loading {
                loading.push(q.name.as_ref());
                if q.changed != 0 {
                    refetching.push(q.name.as_ref());
                }
            }
        }
        json!({
            "__openui_loading": loading,
            "__openui_refetching": refetching,
            "__openui_errors": self.diagnostics().collect::<Vec<_>>(),
        })
    }
}

fn mutation(status: &str, data: Value, error: Value) -> Value {
    Value::object([("status", status.into()), ("data", data), ("error", error)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use openui::{Code, ComponentDef, Library, StreamParser, parse};

    fn library() -> Library {
        Library::builder()
            .component(ComponentDef::new("Stack", "Test root"))
            .root("Stack")
            .build()
            .unwrap()
    }

    fn only(tools: &mut Tools) -> ToolCall {
        let [call]: [ToolCall; 1] = tools.drain().try_into().unwrap();
        call
    }

    #[test]
    fn streaming_and_case_sensitive_authorization_gate_effects() {
        let mut parser = StreamParser::new(&library());
        let mut inputs = Inputs::new();
        let mut tools = Tools::default();
        tools.configure(["read", "Save"]);
        let partial = parser.push(
            "root = Stack()\nitems = Query(\"read\", {}, [])\nsave = Mutation(\"save\", {})\n",
        );
        tools.sync(&partial, &mut inputs);
        assert_eq!(tools.run("save", &partial, &mut inputs), Run::Stop);
        assert!(tools.drain().is_empty());
        let doc = parser.finish();
        tools.sync(&doc, &mut inputs);
        assert_eq!(only(&mut tools).tool, "read");
        assert_eq!(tools.run("save", &doc, &mut inputs), Run::Stop);
        let error = tools.diagnostics().next().unwrap();
        assert_eq!(error.code, "tool-not-found");
        assert_eq!(error.tool_name.as_deref(), Some("save"));
        assert!(error.hint.as_deref().unwrap().contains("Save"));
        assert_eq!(
            json_value(inputs.mutation_result("save").unwrap())["status"],
            "error"
        );
        assert!(tools.drain().is_empty());
    }

    #[test]
    fn references_in_tool_and_arguments_wait_for_all_successful_results() {
        let doc = parse(
            &library(),
            r#"
root = Stack()
child = Query(endpoint, {city: city}, {})
endpoint = config.name
city = account.address.city
account = Query("user", {}, {})
config = Query("config", {}, {name: "not-ready"})
"#,
        );
        let mut inputs = Inputs::new();
        let mut tools = Tools::default();
        tools.configure(["user", "config", "not-ready", "fetch"]);
        tools.sync(&doc, &mut inputs);
        let [account, config]: [ToolCall; 2] = tools.drain().try_into().unwrap();
        assert_eq!(account.tool, "user");
        assert_eq!(config.tool, "config");
        tools.complete(config.id, Ok(json!({"name": "fetch"})), &doc, &mut inputs);
        assert!(tools.drain().is_empty());
        tools.complete(account.id, Err("offline".into()), &doc, &mut inputs);
        assert!(tools.drain().is_empty());
        assert_eq!(tools.run("account", &doc, &mut inputs), Run::Continue);
        let retry = only(&mut tools);
        let account_data = json!({"address": {"city": "Oslo"}});
        tools.complete(retry.id, Ok(account_data.clone()), &doc, &mut inputs);
        let child = only(&mut tools);
        assert_eq!(
            (child.tool.as_str(), child.args),
            ("fetch", json!({"city": "Oslo"}))
        );
        tools.complete(child.id, Ok(Json::Null), &doc, &mut inputs);
        assert_eq!(inputs.query_result("child"), Some(&Value::Null));
        assert!(tools.diagnostics().next().is_none());
        tools.run("account", &doc, &mut inputs);
        let same = only(&mut tools);
        tools.complete(same.id, Ok(account_data), &doc, &mut inputs);
        assert!(tools.drain().is_empty());
        tools.run("account", &doc, &mut inputs);
        let changed = only(&mut tools);
        tools.complete(changed.id, Ok(Json::Null), &doc, &mut inputs);
        assert_eq!(only(&mut tools).args, json!({"city": null}));
    }

    #[test]
    fn changing_a_parent_invalidates_pending_children_and_rechecks_dynamic_authorization() {
        let doc = parse(
            &library(),
            r#"
root = Stack()
source = Query("config", {key: $key}, null)
reader = Query(source.tool, {id: source.id}, null)
"#,
        );
        let mut tools = Tools::default();
        let mut inputs = Inputs::new();
        tools.configure(["config", "read"]);
        tools.sync(&doc, &mut inputs);
        let config = only(&mut tools);
        tools.complete(
            config.id,
            Ok(json!({"tool":"read","id":"a"})),
            &doc,
            &mut inputs,
        );
        let previous = only(&mut tools);
        inputs.set_state("$key", "next".into());
        tools.sync(&doc, &mut inputs);
        let changed = only(&mut tools);
        assert_eq!(changed.tool, "config");
        assert_eq!(
            tools.complete(previous.id, Ok(json!("stale")), &doc, &mut inputs),
            None
        );
        tools.complete(
            changed.id,
            Ok(json!({"tool":"write","id":"b"})),
            &doc,
            &mut inputs,
        );
        assert!(tools.drain().is_empty());
        assert!(inputs.query_result("reader").is_none());
        let error = tools.diagnostics().next().unwrap();
        assert_eq!(error.code, "tool-not-found");
        assert_eq!(error.tool_name.as_deref(), Some("write"));
    }

    #[test]
    fn indirect_reads_invalidate_even_when_args_are_equal_and_before_delivery() {
        let doc = parse(
            &library(),
            r#"
root = Stack()
$term = "a"
predicate = $term == "a" ? "same" : "same"
body = {value: predicate}
items = Query("read", body, [])
"#,
        );
        let mut inputs = Inputs::new();
        let mut tools = Tools::default();
        tools.configure(["read"]);
        tools.sync(&doc, &mut inputs);
        let old = only(&mut tools);
        inputs.set_state("$other", "b".into());
        tools.sync(&doc, &mut inputs);
        assert!(tools.drain().is_empty());
        inputs.set_state("$term", "b".into());
        assert_eq!(
            tools.complete(old.id, Ok(json!("stale")), &doc, &mut inputs),
            None
        );
        assert!(inputs.query_result("items").is_none());
        let new = only(&mut tools);
        assert_eq!(old.args, new.args);
        tools.complete(new.id, Ok(json!("first")), &doc, &mut inputs);
        for term in ["c", "d"] {
            inputs.set_state("$term", term.into());
            tools.sync(&doc, &mut inputs);
        }
        assert_eq!(only(&mut tools).statement, "items");
        assert_eq!(
            inputs.query_result("items").unwrap().as_str(),
            Some("first")
        );
        assert_eq!(tools.status()["__openui_refetching"], json!(["items"]));
    }

    #[test]
    fn cycles_block_readers_but_do_not_label_them_or_shadowed_names() {
        let doc = parse(
            &library(),
            r#"
root = Stack()
blocked = Query("read", {arg: a}, null)
a = Query(toolName, {}, {})
toolName = b.name
b = Query("read", {arg: a}, {})
own = Query("read", {arg: own}, {})
free = Query("read", {rows: @Each(["x"], "free", free)}, own)
"#,
        );
        let errors: BTreeSet<_> = doc
            .diagnostics()
            .iter()
            .filter(|d| d.code == Code::QueryCycle)
            .map(|d| d.statement.as_deref().unwrap())
            .collect();
        assert_eq!(errors, BTreeSet::from(["a", "b", "own"]));
        let mut tools = Tools::default();
        let mut inputs = Inputs::new();
        tools.configure(["read"]);
        tools.sync(&doc, &mut inputs);
        let call = only(&mut tools);
        assert_eq!(call.statement, "free");
        assert_eq!(call.args, json!({"rows": ["x"]}));
        assert_eq!(tools.run("blocked", &doc, &mut inputs), Run::Continue);
        assert!(tools.drain().is_empty());
    }

    #[test]
    fn timed_refresh_keeps_previous_data_until_success_and_resets_detach_work() {
        let doc = parse(
            &library(),
            "root = Stack()\nq = Query(\"poll\", {}, null, 2)",
        );
        let mut tools = Tools::default();
        let mut inputs = Inputs::new();
        let start = Instant::now();
        tools.configure(["poll"]);
        tools.tick(start, &doc, &mut inputs);
        tools.sync(&doc, &mut inputs);
        let first = only(&mut tools);
        tools.complete(first.id, Ok(json!("old")), &doc, &mut inputs);
        tools.tick(start + Duration::from_secs(1), &doc, &mut inputs);
        assert!(tools.drain().is_empty());
        tools.tick(start + Duration::from_secs(2), &doc, &mut inputs);
        let refresh = only(&mut tools);
        tools.tick(start + Duration::from_secs(7), &doc, &mut inputs);
        assert!(tools.drain().is_empty());
        tools.complete(refresh.id, Err("offline".into()), &doc, &mut inputs);
        assert_eq!(inputs.query_result("q").unwrap().as_str(), Some("old"));
        assert_eq!(tools.status()["__openui_errors"][0]["code"], "tool-error");
        tools.tick(start + Duration::from_secs(8), &doc, &mut inputs);
        let obsolete = only(&mut tools);
        tools.reset();
        inputs.clear_tool_results();
        tools.tick(start + Duration::from_secs(20), &doc, &mut inputs);
        assert!(tools.drain().is_empty());
        tools.sync(&doc, &mut inputs);
        let active = only(&mut tools);
        assert_eq!(
            tools.complete(obsolete.id, Ok(json!("wrong mount")), &doc, &mut inputs),
            None
        );
        assert_eq!(
            tools.complete(active.id, Ok(json!("new")), &doc, &mut inputs),
            Some(true)
        );
        assert_eq!(inputs.query_result("q").unwrap().as_str(), Some("new"));
    }

    #[test]
    fn pending_limit_defers_queries_and_rejects_overexpanded_arguments() {
        let mut source =
            String::from("root = Stack()\nlarge = Query(\"read\", {key: $data}, {})\n");
        for i in 0..=MAX_PENDING {
            source.push_str(&format!("q{i} = Query(\"read\", {{}}, {{}})\n"));
        }
        let doc = parse(&library(), &source);
        let mut inputs = Inputs::new();
        let mut data = Value::Null;
        for _ in 0..17 {
            data = Value::array([data.clone(), data]);
        }
        inputs.set_state("$data", data);
        let mut tools = Tools::default();
        tools.configure(["read"]);
        tools.sync(&doc, &mut inputs);
        let batch = tools.drain();
        assert_eq!(batch.len(), MAX_PENDING);
        assert_eq!(tools.diagnostics().next().unwrap().statement, "large");
        tools.complete(batch[0].id, Ok(Json::Null), &doc, &mut inputs);
        assert_eq!(only(&mut tools).statement, format!("q{MAX_PENDING}"));
    }

    #[test]
    fn mutations_are_late_bound_exclusive_and_only_success_resumes() {
        let doc = parse(
            &library(),
            r#"
root = Stack()
$title = "default"
save = Mutation("create", {title: $title})
"#,
        );
        let mut tools = Tools::default();
        let mut inputs = Inputs::new();
        tools.configure(["create"]);
        tools.sync(&doc, &mut inputs);
        assert!(tools.drain().is_empty());
        inputs.set_state("$title", "edited".into());
        let Run::Await(id) = tools.run("save", &doc, &mut inputs) else {
            panic!()
        };
        assert_eq!(tools.run("save", &doc, &mut inputs), Run::Stop);
        assert_eq!(only(&mut tools).args, json!({"title": "edited"}));
        assert_eq!(
            json_value(inputs.mutation_result("save").unwrap())["status"],
            "loading"
        );
        assert_eq!(
            tools.complete(id, Err("denied".into()), &doc, &mut inputs),
            Some(false)
        );
        assert_eq!(
            json_value(inputs.mutation_result("save").unwrap()),
            json!({"status": "error", "error": "denied", "data": null})
        );
        assert_eq!(tools.complete(id, Ok(Json::Null), &doc, &mut inputs), None);
        let Run::Await(retry) = tools.run("save", &doc, &mut inputs) else {
            panic!()
        };
        assert_eq!(only(&mut tools).id, retry);
        assert_eq!(
            tools.complete(retry, Ok(json!(false)), &doc, &mut inputs),
            Some(true)
        );
        assert_eq!(
            json_value(inputs.mutation_result("save").unwrap()),
            json!({"status": "success", "error": null, "data": false})
        );
        assert!(tools.diagnostics().next().is_none());
    }
}
