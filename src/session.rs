#[cfg(feature = "native")]
use crate::renderer::NativeState;
use crate::{
    history,
    mount::{Context, Key, Mount, Node},
    tools::Tools,
};
use indexmap::IndexMap;
use openui_lang::{
    Element, Map, Problem, Stream, Value,
    parse::Parsed,
    problem::Source,
    runtime::{Effect, Event, Runtime},
};
use serde::Serialize;
use serde_json::{Value as Json, json};
use std::{
    collections::{HashMap, VecDeque},
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};
use url::Url;

#[path = "interactions.rs"]
mod interactions;
pub use interactions::PressOutcome;

static NEXT: AtomicU64 = AtomicU64::new(1);
const MAX_SOURCE: usize = 1024 * 1024;
const MAX_EVENTS: usize = 128;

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
impl From<&Problem> for Issue {
    fn from(p: &Problem) -> Self {
        Self {
            source: match p.source {
                Source::Parser => "parser",
                Source::Runtime => "runtime",
                Source::Query => "query",
                Source::Mutation => "mutation",
            },
            code: p.code,
            statement_id: p.statement_id.clone(),
            component: p.component.clone(),
            path: p.path.clone(),
            message: p.message.clone(),
            hint: p.hint.clone(),
            severity: p.warning.then_some("warning"),
            tool_name: p.tool_name.clone(),
        }
    }
}

/// Owned by the app, one per independently mounted response.
pub struct RenderSession {
    pub(crate) views: crate::Library,
    generation: StreamId,
    parent: Key,
    revision: u64,
    phase: Phase,
    /// The decoded program, parsed as it arrives.
    stream: Stream,
    runtime: Runtime,
    tree: Option<Element>,
    /// Problems evaluating `tree`.
    problems: Vec<Problem>,
    pub(crate) mount: Mount,
    #[cfg(feature = "native")]
    pub(crate) native: NativeState,
    /// Streamed text before decoding stored-message markers (spec §1.2).
    raw: String,
    attempt: usize,
    tools: Tools,
    continuations: HashMap<u64, interactions::Continuation>,
    /// The host's first and latest `tick`. The session never reads the
    /// clock itself, because `Instant::now` panics on `wasm32-unknown-unknown`.
    clock: Option<(Instant, Instant)>,
    wake_ms: Option<u64>,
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
        let generation = fresh();
        Self {
            runtime: Runtime::new(views.parser().clone()),
            views,
            generation,
            parent: Key(generation.0),
            revision: 0,
            phase: Phase::Empty,
            stream: Stream::new(),
            tree: None,
            problems: vec![],
            mount: Mount::default(),
            #[cfg(feature = "native")]
            native: NativeState::default(),
            raw: String::new(),
            attempt: 0,
            tools: Tools::default(),
            continuations: HashMap::new(),
            clock: None,
            wake_ms: None,
            events: vec![],
            issues: vec![],
            changed: false,
            action_issue: None,
        }
    }
    #[cfg(feature = "native")]
    pub(crate) fn stream_id(&self) -> StreamId {
        self.generation
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    /// The running page: its parsed program, state store, queries and mutations.
    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }
    /// The decoded program text so far.
    pub fn source(&self) -> &str {
        self.stream.text()
    }
    /// A `$variable`, or a page-level form field as `{value, componentType}`.
    pub fn state(&self, name: &str) -> Option<&Value> {
        self.runtime.store().get(name)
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
    /// OpenUI Lang §9.2 source of the current render, not of the original text:
    /// named components keep their statements, bindings stay `$variables`, and
    /// the current `$variable` values follow. `None` while nothing renders.
    pub fn rendered(&self) -> Option<String> {
        let state: Map = self
            .runtime
            .store()
            .snapshot()
            .into_iter()
            .filter(|(name, _)| name.starts_with('$'))
            .collect();
        let tree = self.tree.as_ref()?;
        Some(openui_lang::serialize::program(
            tree,
            &state,
            self.views.parser(),
        ))
    }
    #[cfg(feature = "native")]
    pub(crate) fn root(&self) -> Option<Node<'_>> {
        Some(Node::root(self.parent, self.tree.as_ref()?))
    }
    pub(crate) fn active(&self) -> bool {
        matches!(self.phase, Phase::Streaming | Phase::Finished)
    }
    #[cfg(feature = "native")]
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    fn detach(&mut self) {
        self.generation = fresh();
        self.tools.reset();
        self.wake_ms = None;
        self.continuations.clear();
        #[cfg(feature = "native")]
        self.native.detach();
        self.events.clear();
        self.action_issue = None;
    }
    /// A fresh runtime: no tool results or suspended plans. `keep` carries
    /// over what the user changed.
    fn reset_runtime(&mut self, keep: bool) {
        self.wake_ms = None;
        self.continuations.clear();
        let mut runtime = Runtime::new(self.views.parser().clone());
        if keep {
            runtime.restore(&self.runtime.store().changed(), IndexMap::new());
        }
        self.runtime = runtime;
    }
    fn start(&mut self, keep: bool) {
        self.detach();
        self.reset_runtime(keep);
        self.stream = Stream::new();
        self.raw.clear();
        self.attempt = 0;
        if !keep {
            self.parent = Key(self.generation.0);
            self.mount = Mount::default();
            #[cfg(feature = "native")]
            {
                self.native = NativeState::default();
            }
        }
    }
    /// Start a new mounted response. Old tokens cannot append to it.
    pub fn begin(&mut self) -> StreamId {
        self.start(false);
        self.publish(vec![]);
        self.phase = Phase::Streaming;
        let parsed = self.stream.push("", false, self.views.parser());
        self.set_program(parsed);
        self.refresh();
        self.generation
    }
    /// Feed one ordered batch of decoded text deltas, typically once per frame.
    /// `]]>openui:` marker lines are decoded as in a stored message.
    #[must_use]
    pub fn push(&mut self, id: StreamId, delta: &str) -> bool {
        self.push_many(id, [delta])
    }
    /// Append an ordered batch (e.g. one frame of model tokens) with at most one refresh.
    #[must_use]
    pub fn push_many(
        &mut self,
        id: StreamId,
        deltas: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> bool {
        if self.generation != id || self.phase != Phase::Streaming {
            return false;
        }
        let start = self.raw.len();
        for delta in deltas {
            let delta = delta.as_ref();
            if self.raw.len().saturating_add(delta.len()) > MAX_SOURCE {
                self.raw.truncate(start);
                return self.overflow();
            }
            self.raw.push_str(delta);
        }
        if self.raw.len() != start && self.advance(false) {
            self.refresh();
        }
        self.active()
    }
    #[must_use]
    pub fn finish(&mut self, id: StreamId) -> bool {
        if self.generation != id || self.phase != Phase::Streaming {
            return false;
        }
        self.phase = Phase::Finished;
        self.advance(true);
        self.refresh();
        self.active()
    }
    /// Bring the parser up to the decoded program. A regenerated `content`
    /// section restarts parsing in place, keeping user state.
    fn advance(&mut self, end: bool) -> bool {
        let (decoded, attempt) = history::decode_stream(&self.raw, end);
        if !end && self.attempt == attempt && decoded.program == self.stream.text() {
            return false;
        }
        let parsed = self.stream.set(&decoded.program, end, self.views.parser());
        if self.attempt != attempt {
            self.reset_runtime(true);
            self.attempt = attempt;
        }
        self.set_program(parsed);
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
        self.phase = Phase::Finished;
        if let Some(ctx) = context {
            self.restore(ctx);
        }
        let parsed = self.stream.set(source, true, self.views.parser());
        self.set_program(parsed);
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
    /// The program in stored-message form, with what the user changed
    /// (`$variables` and form fields) as its context.
    pub fn stored_message(&self) -> String {
        let state = Value::Map(self.runtime.store().changed()).to_json();
        history::encode(
            self.source(),
            Some(&self.views.identity()),
            Some(&json!({ "formState": state })),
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
        let lib = &self.views;
        if msg
            .library
            .as_deref()
            .is_some_and(|id| id != lib.id() && id != lib.identity())
            || msg
                .library_version
                .as_deref()
                .is_some_and(|version| version != lib.version())
        {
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
    /// Stored `formState`: `$variables`, page-level fields and forms, as the
    /// runtime's store holds them.
    fn restore(&mut self, ctx: &Json) {
        let Some(state) = ctx.get("formState").and_then(Json::as_object) else {
            return;
        };
        let state: Map = state
            .iter()
            .map(|(name, v)| (name.clone(), Value::from_json(v)))
            .collect();
        self.runtime.restore(&state, IndexMap::new());
    }
    /// Hand a new parse to the runtime; queries run once the stream has ended.
    fn set_program(&mut self, parsed: Parsed) {
        let effects = self
            .runtime
            .set_program(parsed, self.phase == Phase::Streaming);
        self.run(effects);
    }
    /// Carry out the runtime's effects: tool fetches go to the host queue (or
    /// fail at once when unauthorized), host events to the event queue.
    fn run(&mut self, effects: Vec<Effect>) {
        let mut effects = VecDeque::from(effects);
        while let Some(effect) = effects.pop_front() {
            match effect {
                Effect::Fetch {
                    id,
                    statement,
                    tool,
                    args,
                    mutation,
                } => {
                    if let Err(error) = self.tools.submit(id, statement, tool, &args, mutation) {
                        self.continuations.remove(&id);
                        let now = self.clock();
                        effects.extend(self.runtime.deliver(id, Err(error), now));
                    }
                }
                Effect::Event(event) => self.emit(event),
                Effect::Wake { at_ms } => self.wake_ms = Some(at_ms),
                Effect::Redraw => {}
            }
        }
    }
    fn emit(&mut self, event: Event) {
        if event.kind == "open_url"
            && !event
                .params
                .get("url")
                .and_then(Value::as_str)
                .and_then(|url| Url::parse(url).ok())
                .is_some_and(|u| {
                    matches!(u.scheme(), "https" | "http")
                        && u.has_host()
                        && u.username().is_empty()
                        && u.password().is_none()
                })
        {
            self.action_issue = Some(Issue::new(
                "unsafe-url",
                "Only HTTP(S) links without credentials are allowed",
            ));
            return;
        }
        if self.events.len() >= MAX_EVENTS {
            self.action_issue = Some(Issue::new("limit-exceeded", "Host event queue is full"));
            return;
        }
        let form_state = if let Some(scope) = &event.form_name {
            // A snapshot can include the whole page or edits to fields since removed.
            let mut scoped = serde_json::Map::new();
            let mut fields = serde_json::Map::new();
            for field in self.mount.fields.values() {
                if field.address.scope.as_ref() != Some(scope) {
                    continue;
                }
                if let Some(name) = &field.binding {
                    if let Some(value) = self.state(name) {
                        scoped.insert(name.clone(), value.to_json());
                    }
                } else if let Value::Map(snapshot) = &event.form_state
                    && let Some(Value::Map(data)) = snapshot.get(scope)
                    && let Some(value) = data.get(&field.address.name)
                {
                    fields.insert(field.address.name.clone(), value.to_json());
                }
            }
            if !fields.is_empty() {
                scoped.insert(scope.clone(), Json::Object(fields));
            }
            Json::Object(scoped)
        } else {
            event.form_state.to_json()
        };
        self.events.push(HostEvent {
            kind: event.kind,
            human_friendly_message: event.message,
            params: Value::Map(event.params).to_json(),
            form_name: event.form_name,
            form_state,
        });
    }
    /// Milliseconds on the runtime's clock: from the host's first `tick` to its
    /// latest, or 0 before any tick.
    fn clock(&self) -> u64 {
        self.clock.map_or(0, |(epoch, now)| {
            now.saturating_duration_since(epoch).as_millis() as u64
        })
    }
    fn refresh(&mut self) {
        let (tree, problems) = self.runtime.tree();
        self.tree = tree;
        self.problems = problems;
        let cx = Context {
            previous: &self.mount,
            runtime: &self.runtime,
            library: &self.views,
        };
        let root = self.tree.as_ref().map(|e| Node::root(self.parent, e));
        let next = Mount::build(root, cx);
        #[cfg(feature = "native")]
        self.native.sync(&next);
        self.mount = next;
        self.revision += 1;
        if self.phase == Phase::Finished {
            self.report();
        }
    }
    fn report(&mut self) {
        let mut issues: Vec<_> = self
            .runtime
            .parsed()
            .errors
            .iter()
            .chain(&self.problems)
            .map(Issue::from)
            .collect();
        issues.extend(self.mount.issues.iter().cloned());
        issues.extend(self.tools.diagnostics().cloned());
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
    #[cfg(feature = "native")]
    pub(crate) fn choose(&mut self, key: Key, value: String) {
        if self.active()
            && let Some(choice) = self.mount.choices.get_mut(&key)
        {
            *choice = value;
            self.refresh();
        }
    }
    /// Write a `$binding` from a native control that has no field, e.g. a dismissed Callout.
    #[cfg(feature = "native")]
    pub(crate) fn set_binding(&mut self, name: &str, value: Value) {
        if self.active() {
            let effects = self.runtime.write(name, value);
            self.run(effects);
            self.refresh();
        }
    }
}
