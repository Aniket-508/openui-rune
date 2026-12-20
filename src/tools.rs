//! Host plumbing for the runtime's tool fetches: the allowlist, opaque request
//! ids, the bound on outstanding calls and per-statement tool diagnostics. The
//! runtime decides what to fetch and when; nothing here outlives the mount.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};

use openui_lang::{Value, runtime::ToolError};
use serde::Serialize;
use serde_json::Value as Json;

use crate::Issue;

// The host may have drained a call without completing it. Count both cases.
pub(crate) const MAX_PENDING: usize = 128;
pub(crate) const MAX_DEFERRED: usize = 128;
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

struct Pending {
    /// The runtime's id for this fetch.
    fetch: u64,
    statement: String,
    tool: String,
    mutation: bool,
}

/// An empty allowlist denies every tool. Reset before switching runtimes.
#[derive(Default)]
pub(crate) struct Tools {
    allowlist: BTreeSet<String>,
    pending: HashMap<u64, Pending>,
    /// Ready for the host to drain.
    queue: Vec<ToolCall>,
    /// Waiting for an outstanding call to finish.
    deferred: VecDeque<ToolCall>,
    errors: BTreeMap<String, Issue>,
}

impl Tools {
    pub fn running(&self, statement: &str) -> bool {
        self.pending
            .values()
            .any(|p| p.mutation && p.statement == statement)
    }
    /// Replace the exact, case-sensitive set of authorized tool names.
    pub fn configure(&mut self, allowlist: impl IntoIterator<Item = impl Into<String>>) {
        self.reset();
        self.allowlist = allowlist.into_iter().map(Into::into).collect();
    }

    /// Detach replies while retaining the host's policy.
    pub fn reset(&mut self) {
        let allowlist = std::mem::take(&mut self.allowlist);
        *self = Self::default();
        self.allowlist = allowlist;
    }

    /// Take a runtime fetch. A new fetch of a query supersedes its previous
    /// one, which is dropped before the host sees it or ignored on reply. An
    /// `Err` is the failure to deliver to the runtime right away.
    pub fn submit(
        &mut self,
        fetch: u64,
        statement: String,
        tool: String,
        args: &Value,
        mutation: bool,
    ) -> Result<(), ToolError> {
        if !mutation {
            self.pending
                .retain(|_, p| p.mutation || p.statement != statement);
            let live = |call: &ToolCall| call.mutation || call.statement != statement;
            self.queue.retain(live);
            self.deferred.retain(live);
            self.promote();
        }
        if !self.allowlist.contains(&tool) {
            let hint = if self.allowlist.is_empty() {
                "Configure an authorized tool provider before running tools".into()
            } else {
                let names: Vec<_> = self.allowlist.iter().map(String::as_str).collect();
                format!("Available tools: {}", names.join(", "))
            };
            let tools = self.allowlist.iter().cloned().collect();
            let message = "No authorized provider for this tool";
            let issue = Issue {
                hint: Some(hint),
                ..issue(&statement, tool, mutation, "tool-not-found", message)
            };
            self.errors.insert(statement, issue);
            return Err(ToolError::NotFound { tools });
        }
        if self.pending.len() >= MAX_PENDING + MAX_DEFERRED {
            let message = "Tool queue is full";
            let problem = issue(&statement, tool, mutation, "limit-exceeded", message);
            self.errors.insert(statement, problem);
            return Err(ToolError::Failed(message.into()));
        }
        self.errors.remove(&statement);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let call = ToolCall {
            id,
            statement: statement.clone(),
            tool: tool.clone(),
            args: args.to_json(),
            mutation,
        };
        self.pending.insert(
            id,
            Pending {
                fetch,
                statement,
                tool,
                mutation,
            },
        );
        if self.outstanding() > MAX_PENDING {
            self.deferred.push_back(call);
        } else {
            self.queue.push(call);
        }
        Ok(())
    }

    /// Calls the host holds or may drain, beyond the deferred ones.
    fn outstanding(&self) -> usize {
        self.pending.len() - self.deferred.len()
    }

    pub fn drain(&mut self) -> Vec<ToolCall> {
        std::mem::take(&mut self.queue)
    }

    /// The runtime fetch a host reply answers. `None` ignores an obsolete,
    /// duplicate or never-issued id.
    pub fn complete(&mut self, id: u64, result: &Result<Json, String>) -> Option<u64> {
        if self.deferred.iter().any(|call| call.id == id) {
            return None;
        }
        let Pending {
            fetch,
            statement,
            tool,
            mutation,
        } = self.pending.remove(&id)?;
        match result {
            Ok(_) => {
                self.errors.remove(&statement);
            }
            Err(message) => {
                let issue = issue(&statement, tool, mutation, "tool-error", message);
                self.errors.insert(statement, issue);
            }
        }
        self.promote();
        Some(fetch)
    }

    fn promote(&mut self) {
        while self.outstanding() < MAX_PENDING
            && let Some(call) = self.deferred.pop_front()
        {
            self.queue.push(call);
        }
    }

    pub fn diagnostics(&self) -> impl Iterator<Item = &Issue> {
        self.errors.values()
    }
}

fn issue(
    statement: &str,
    tool: String,
    mutation: bool,
    code: &'static str,
    message: &str,
) -> Issue {
    Issue {
        source: if mutation { "mutation" } else { "query" },
        statement_id: Some(statement.to_owned()),
        tool_name: Some(tool),
        ..Issue::new(code, message)
    }
}
