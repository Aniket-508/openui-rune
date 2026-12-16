//! Query dependencies are reads of the checked tool and argument nodes,
//! not of the defaults, refresh interval or currently evaluated values.
//! Lowering already inlined plain references and resolved @Each shadowing.

use std::sync::Arc;

use super::{Code, Diagnostic, Document, Node, Source};

/// The inputs read by one automatic query (spec section 6.1).
#[derive(Clone, Debug)]
pub struct QueryDependencies {
    /// Statement name, in the same namespace as [`Document::request`].
    pub name: Arc<str>,
    /// State reads, including those through ordinary statements.
    pub states: Vec<Arc<str>>,
    /// Query reads, indexed into [`Document::query_dependencies`].
    pub queries: Vec<usize>,
    /// This query belongs to a cycle, not merely downstream of one.
    pub cyclic: bool,
}

impl Document {
    /// One entry per query in statement order, empty until the stream ends.
    pub fn query_dependencies(&self) -> &[QueryDependencies] {
        &self.query_dependencies
    }

    /// Query indices in dependency-first order. A cyclic query is never
    /// runnable; its dependents must still wait for its missing result.
    pub fn query_schedule(&self) -> &[usize] {
        &self.query_order
    }

    pub(crate) fn index_queries(&mut self) {
        if self.queries.is_empty() {
            return;
        }
        let mut readers = vec![Vec::new(); self.queries.len()];
        for (index, query) in self.queries.iter().enumerate() {
            let mut deps = QueryDependencies {
                name: query.name.clone(),
                states: Vec::new(),
                queries: Vec::new(),
                cyclic: false,
            };
            for node in query.tool.iter().chain(&query.args) {
                deps.visit(node, self);
            }
            deps.states.sort_unstable();
            deps.states.dedup();
            deps.queries.sort_unstable();
            deps.queries.dedup();
            for &source in &deps.queries {
                readers[source].push(index);
            }
            self.query_dependencies.push(deps);
        }

        // Kosaraju's two passes. A chain of queries can be much longer
        // than the expression depth limit, so neither DFS uses recursion.
        let graph = &mut self.query_dependencies;
        let mut seen = vec![false; graph.len()];
        let mut stack = Vec::new();
        for start in 0..graph.len() {
            if seen[start] {
                continue;
            }
            stack.push((start, false));
            while let Some((i, exiting)) = stack.pop() {
                if exiting {
                    self.query_order.push(i);
                } else if !seen[i] {
                    seen[i] = true;
                    stack.push((i, true));
                    for &j in graph[i].queries.iter().rev() {
                        stack.push((j, false));
                    }
                }
            }
        }
        seen.fill(false);
        let mut component = Vec::new();
        for &start in self.query_order.iter().rev() {
            if seen[start] {
                continue;
            }
            component.clear();
            component.push(start);
            seen[start] = true;
            let mut pos = 0;
            while pos < component.len() {
                for &j in &readers[component[pos]] {
                    if !seen[j] {
                        component.push(j);
                        seen[j] = true;
                    }
                }
                pos += 1;
            }
            if component.len() > 1
                || graph[start].queries.contains(&start)
            {
                for &i in &component {
                    graph[i].cyclic = true;
                    let mut diagnostic = Diagnostic::new(
                        Source::Parser,
                        Code::QueryCycle,
                        "This query depends on its own result and cannot run",
                    );
                    diagnostic.statement =
                        Some(graph[i].name.to_string());
                    diagnostic.hint = Some(
                        "Break the cycle in the tool or arguments"
                            .into(),
                    );
                    self.diagnostics.push(diagnostic);
                }
            }
        }
    }
}

impl QueryDependencies {
    fn visit(&mut self, node: &Node, doc: &Document) {
        match node {
            Node::State(name) | Node::Assign(name, _) => {
                self.states.push(name.clone())
            }
            Node::Query(name) => {
                self.queries.push(doc.query_index[name])
            }
            Node::Array(items) | Node::Builtin(_, items) => {
                for item in items {
                    self.visit(item, doc);
                }
            }
            Node::Object(fields) => {
                for (_, value) in fields {
                    self.visit(value, doc);
                }
            }
            Node::Element(element) => {
                for (_, _, prop) in &element.props {
                    self.visit(prop, doc);
                }
            }
            Node::Unary(_, a)
            | Node::Member(a, _)
            | Node::OpenUrl(a)
            | Node::ActionList(a) => {
                self.visit(a, doc);
            }
            Node::Binary(_, a, b)
            | Node::Index(a, b)
            | Node::Each {
                array: a,
                template: b,
                ..
            } => {
                self.visit(a, doc);
                self.visit(b, doc);
            }
            Node::Ternary(a, b, c) => {
                self.visit(a, doc);
                self.visit(b, doc);
                self.visit(c, doc);
            }
            Node::Function(_, args) | Node::CustomAction(_, args) => {
                for arg in args.iter().flatten() {
                    self.visit(arg, doc);
                }
            }
            Node::ToAssistant(message, context) => {
                self.visit(message, doc);
                if let Some(value) = context {
                    self.visit(value, doc);
                }
            }
            // A deferred write or action target is not a read.
            Node::Lit(_)
            | Node::Mutation(_)
            | Node::LoopVar(_)
            | Node::Set(..)
            | Node::Reset(_)
            | Node::Run(..)
            | Node::NoAction => {}
        }
    }
}
