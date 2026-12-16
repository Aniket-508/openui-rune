use crate::{
    history, json_value,
    mount::{Address, Key, Mount, Node},
    runtime_value,
    tools::Tools,
    view::Widgets,
};
use openui::{Document, Evaluation, Inputs, Library, Limits, StreamParser, Value};
use serde::Serialize;
use serde_json::{Value as Json, json};
use std::{
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
};

#[path = "interactions.rs"]
mod interactions;
use interactions::Plan;

static NEXT: AtomicU64 = AtomicU64::new(1);
const MAX_SOURCE: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamId(u64);
fn fresh() -> StreamId {
    StreamId(NEXT.fetch_add(1, Ordering::Relaxed))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Empty,
    Streaming,
    Finished,
    Cancelled,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HostEvent {
    #[serde(rename = "type")]
    pub kind: String,
    pub human_friendly_message: String,
    pub params: Json,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form_name: Option<String>,
    pub form_state: Json,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub source: &'static str,
    pub code: &'static str,
    pub statement_id: Option<String>,
    pub component: Option<String>,
    pub path: Option<String>,
    pub message: String,
    pub hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
}
impl Issue {
    pub(crate) fn new(code: &'static str, message: &str) -> Self {
        Self {
            source: "runtime",
            code,
            message: message.into(),
            statement_id: None,
            component: None,
            path: None,
            hint: None,
            severity: None,
            tool_name: None,
        }
    }
}
impl From<&openui::Diagnostic> for Issue {
    fn from(d: &openui::Diagnostic) -> Self {
        Self {
            source: d.source.as_str(),
            code: d.code.as_str(),
            statement_id: d.statement.clone(),
            component: d.component.clone(),
            path: d.path.clone(),
            message: d.message.clone(),
            hint: d.hint.clone(),
            severity: (d.severity == openui::Severity::Warning).then_some("warning"),
            tool_name: None,
        }
    }
}

/// Owned by the app, one per independently mounted response.
pub struct RenderSession {
    library: Library,
    pub(crate) views: Option<crate::Library>,
    generation: StreamId,
    parent: Key,
    revision: u64,
    phase: Phase,
    parser: Option<StreamParser>,
    source: String,
    doc: Document,
    inputs: Inputs,
    evaluation: Evaluation,
    pub(crate) mount: Mount,
    pub(crate) widgets: Widgets,
    edits: HashMap<Address, Json>,
    /// Streamed text before decoding stored-message markers (spec §1.2).
    raw: String,
    tools: Tools,
    waiting: HashMap<u64, Plan>,
    events: Vec<HostEvent>,
    issues: Vec<Issue>,
    changed: bool,
    action_issue: Option<Issue>,
}

impl Default for RenderSession {
    fn default() -> Self {
        Self::new(crate::Library::default())
    }
}
impl RenderSession {
    /// A session parsing with `library`. Share one library across sessions by cloning it.
    pub fn new(views: crate::Library) -> Self {
        let library = views.parser().clone();
        let doc = openui::parse(&library, "");
        let inputs = Inputs::new();
        let evaluation = doc.evaluate(&inputs);
        let generation = fresh();
        Self {
            library,
            views: Some(views),
            generation,
            parent: Key(generation.0),
            revision: 0,
            phase: Phase::Empty,
            parser: None,
            source: String::new(),
            doc,
            inputs,
            evaluation,
            mount: Mount::default(),
            widgets: Widgets::default(),
            edits: HashMap::new(),
            raw: String::new(),
            tools: Tools::default(),
            waiting: HashMap::new(),
            events: vec![],
            issues: vec![],
            changed: false,
            action_issue: None,
        }
    }
    pub(crate) fn stream_id(&self) -> StreamId {
        self.generation
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn document(&self) -> &Document {
        &self.doc
    }
    pub fn inputs(&self) -> &Inputs {
        &self.inputs
    }
    pub fn evaluation(&self) -> &Evaluation {
        &self.evaluation
    }
    pub fn source(&self) -> &str {
        self.parser
            .as_ref()
            .map_or(&self.source, StreamParser::text)
    }
    pub fn state(&self, name: &str) -> Option<&Value> {
        self.inputs.state(name).or_else(|| {
            self.doc
                .state_defaults()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| v)
        })
    }
    pub fn diagnostics(&self) -> &[Issue] {
        &self.issues
    }
    /// `Some(&[])` explicitly signals recovery from a previous error.
    pub fn take_diagnostics(&mut self) -> Option<&[Issue]> {
        std::mem::take(&mut self.changed).then_some(&self.issues)
    }
    pub fn drain_events(&mut self) -> Vec<HostEvent> {
        std::mem::take(&mut self.events)
    }
    pub fn widget_key(&self, statement: &str) -> Option<String> {
        let key = self.mount.statements.get(statement)?;
        Some(
            self.mount
                .fields
                .get(key)
                .and_then(|f| f.focus(*key))
                .unwrap_or_else(|| key.id()),
        )
    }
    pub(crate) fn root(&self) -> Option<Node<'_>> {
        Some(Node::root(self.parent, self.evaluation.root()?))
    }
    pub(crate) fn active(&self) -> bool {
        matches!(self.phase, Phase::Streaming | Phase::Finished)
    }
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    fn detach(&mut self) {
        self.generation = fresh();
        self.waiting.clear();
        self.tools.reset();
        self.inputs.clear_tool_results();
        self.widgets.open = None;
        self.events.clear();
        self.action_issue = None;
    }
    fn start(&mut self, keep: bool) {
        self.detach();
        self.parser = None;
        self.source.clear();
        self.raw.clear();
        if !keep {
            self.parent = Key(self.generation.0);
            self.inputs = Inputs::new();
            self.edits.clear();
            self.mount = Mount::default();
            self.widgets = Widgets::default();
        }
    }
    /// Start a new mounted response. Old tokens cannot append to it.
    pub fn begin(&mut self) -> StreamId {
        self.start(false);
        self.publish(vec![]);
        self.phase = Phase::Streaming;
        let mut parser = StreamParser::with_limits(&self.library, Limits::default());
        self.doc = parser.push("");
        self.parser = Some(parser);
        self.refresh();
        self.generation
    }
    /// Feed one ordered batch of decoded text deltas, typically once per frame.
    /// `]]>openui:` marker lines are decoded as in a stored message.
    #[must_use]
    pub fn push(&mut self, id: StreamId, delta: &str) -> bool {
        if self.generation != id || self.phase != Phase::Streaming {
            return false;
        }
        if self.raw.len().saturating_add(delta.len()) > MAX_SOURCE {
            return self.overflow();
        }
        if !delta.is_empty() {
            self.raw.push_str(delta);
            if self.advance(false) {
                self.refresh();
            }
        }
        self.active()
    }
    #[must_use]
    pub fn finish(&mut self, id: StreamId) -> bool {
        if self.generation != id || self.phase != Phase::Streaming {
            return false;
        }
        self.advance(true);
        self.doc = self.parser.as_mut().unwrap().finish();
        self.phase = Phase::Finished;
        self.refresh();
        self.active()
    }
    /// Bring the parser up to the decoded program. A regenerated `content`
    /// section restarts parsing in place, keeping user state.
    fn advance(&mut self, end: bool) -> bool {
        let program = if end {
            history::decode(&self.raw).program
        } else {
            history::decode_partial(&self.raw).program
        };
        let parser = self.parser.as_mut().unwrap();
        let delta = match program.strip_prefix(parser.text()) {
            Some(delta) => delta,
            None => {
                *parser = StreamParser::with_limits(&self.library, Limits::default());
                &program
            }
        };
        if delta.is_empty() {
            return false;
        }
        self.doc = parser.push(delta);
        true
    }
    #[must_use]
    pub fn cancel(&mut self, id: StreamId) -> bool {
        if self.generation != id || self.phase != Phase::Streaming {
            return false;
        }
        self.detach();
        self.phase = Phase::Cancelled;
        true
    }
    fn overflow(&mut self) -> bool {
        self.detach();
        self.phase = Phase::Cancelled;
        self.publish(vec![Issue::new(
            "limit-exceeded",
            "OpenUI response exceeds 1 MiB",
        )]);
        false
    }
    /// Load a new, complete response, discarding any previous user state.
    /// `]]>openui:` marker lines are decoded; stored context is ignored.
    #[must_use]
    pub fn replace(&mut self, source: &str) -> bool {
        self.load(&history::decode(source).program, false, None)
    }
    /// Replace the source of the same response, retaining user edits and control identity.
    #[must_use]
    pub fn update(&mut self, source: &str) -> bool {
        self.load(&history::decode(source).program, true, None)
    }
    fn load(&mut self, source: &str, keep: bool, context: Option<&Json>) -> bool {
        if source.len() > MAX_SOURCE {
            return self.overflow();
        }
        self.start(keep);
        self.source.push_str(source);
        self.phase = Phase::Finished;
        self.doc = openui::parse(&self.library, source);
        if let Some(ctx) = context {
            self.restore(ctx);
        }
        self.refresh();
        self.active()
    }
    /// Invoke only after an edit response has finished streaming.
    #[must_use]
    pub fn apply_patch(&mut self, patch: &str) -> bool {
        if self.phase != Phase::Finished {
            return false;
        }
        if patch.len() > MAX_SOURCE {
            return self.overflow();
        }
        let next = history::merge(self.source(), patch);
        self.update(&next)
    }
    pub fn stored_message(&self) -> String {
        let mut state = self.snapshot(None);
        for field in self.mount.fields.values() {
            if let Some(scope) = &field.address.scope
                && state.get(scope).is_none()
            {
                state[scope] = self.snapshot(Some(scope))[scope].take();
            }
        }
        let id = self.views.as_ref().map(crate::Library::identity);
        history::encode(
            self.source(),
            id.as_deref(),
            Some(&json!({"formState":state})),
            self.phase == Phase::Finished,
        )
    }
    /// Unfinished marked history is display-only. Explicitly resume with a new stream instead of firing tools.
    #[must_use]
    pub fn load_message(&mut self, text: &str) -> bool {
        if text.len() > MAX_SOURCE * 2 {
            return self.overflow();
        }
        let msg = history::decode(text);
        if msg.library.as_deref().is_some_and(|id| {
            self.views
                .as_ref()
                .is_none_or(|lib| id != lib.id() && id != lib.identity())
        }) || msg.library_version.as_deref().is_some_and(|version| {
            self.views
                .as_ref()
                .is_none_or(|lib| version != lib.version())
        }) {
            self.detach();
            self.phase = Phase::Cancelled;
            self.publish(vec![Issue::new(
                "library-mismatch",
                "Stored response requires a different library",
            )]);
            return false;
        }
        if msg.marked && !msg.complete {
            let id = self.begin();
            if let Some(ctx) = &msg.context {
                self.restore(ctx);
            }
            return self.push(id, &msg.program) && self.cancel(id);
        }
        self.load(&msg.program, false, msg.context.as_ref())
    }
    fn restore(&mut self, ctx: &Json) {
        let Some(state) = ctx.get("formState").and_then(Json::as_object) else {
            return;
        };
        // A field is `{value, componentType}` or a bare string; any other
        // object is a form scope holding fields.
        let value = |v: &Json| match v {
            Json::String(_) => Some(v.clone()),
            Json::Object(o) if o.contains_key("componentType") => o.get("value").cloned(),
            _ => None,
        };
        for (name, v) in state {
            if name.starts_with('$') {
                self.inputs.set_state(name, runtime_value(v));
            } else if let Some(v) = value(v) {
                let address = Address {
                    scope: None,
                    name: name.clone(),
                };
                self.edits.insert(address, v);
            } else if let Some(fields) = v.as_object() {
                for (field, v) in fields {
                    if let Some(v) = value(v) {
                        let address = Address {
                            scope: Some(name.clone()),
                            name: field.clone(),
                        };
                        self.edits.insert(address, v);
                    }
                }
            }
        }
    }
    fn refresh(&mut self) {
        if self.phase == Phase::Finished {
            self.tools.sync(&self.doc, &mut self.inputs);
        }
        let evaluation = self.doc.evaluate(&self.inputs);
        let root = evaluation.root().map(|e| Node::root(self.parent, e));
        let next = Mount::build(root, &self.mount, &self.edits, self.views.as_ref());
        self.widgets.sync(&next);
        self.mount = next;
        self.evaluation = evaluation;
        self.revision += 1;
        if self.phase == Phase::Finished {
            self.report();
        }
    }
    fn report(&mut self) {
        let mut issues: Vec<_> = self
            .doc
            .diagnostics()
            .iter()
            .chain(self.evaluation.diagnostics())
            .map(Issue::from)
            .collect();
        issues.extend(self.mount.issues.iter().cloned());
        issues.extend(self.tools.diagnostics().map(|d| Issue {
            source: d.source,
            statement_id: Some(d.statement.clone()),
            hint: d.hint.clone(),
            tool_name: d.tool_name.clone(),
            ..Issue::new(d.code, &d.message)
        }));
        issues.extend(self.action_issue.iter().cloned());
        self.publish(issues);
    }
    fn publish(&mut self, issues: Vec<Issue>) {
        if self.issues != issues {
            self.issues = issues;
            self.changed = true;
        }
    }
    /// Select a tab, or open an accordion section ("" closes all).
    pub(crate) fn choose(&mut self, key: Key, value: String) {
        if self.active()
            && let Some(choice) = self.mount.choices.get_mut(&key)
        {
            *choice = value;
            self.refresh();
        }
    }
    /// Write a `$binding` from a native control that has no field, e.g. a dismissed Callout.
    pub(crate) fn set_binding(&mut self, name: &str, value: Value) {
        if self.active() {
            self.inputs.set_state(name, value);
            self.refresh();
        }
    }
}
