//! Incremental editing (spec sections 2.3 and 7).

use std::collections::HashMap;

use crate::lexer::{Tok, lex};
use crate::lower::Statement;
use crate::syntax::{self, Expr};
use crate::{Limits, StatementKind, source};

struct Definition<'a> {
    text: &'a str,
    statement: Statement,
}

/// Merge a *finished* patch into an OpenUI program. Both inputs may
/// be fenced. This operation needs no component library and never
/// reads or modifies the host's state store.
///
/// Never merge a streaming prefix: a partial root could orphan and
/// delete definitions that will be referenced later in the patch.
pub fn merge_statements(current: &str, patch: &str) -> String {
    let current = source::prepare(current);
    let patch = source::prepare(patch);
    let mut order: Vec<Option<Definition<'_>>> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for (source, editing) in [(&current, false), (&patch, true)] {
        let tokens = lex(source);
        let scan = syntax::scan(&tokens.tokens);
        for raw in scan.completed.into_iter().chain(scan.pending) {
            let Some(last) =
                raw.tokens.iter().rfind(|t| t.tok != Tok::Newline)
            else {
                // An empty right hand side does not redefine a name.
                continue;
            };
            if editing
                && raw.tokens[0].start == last.start
                && last.tok == Tok::Null
            {
                if let Some(i) = index.remove(raw.name) {
                    // Leave a hole so deleting many names stays linear.
                    order[i] = None;
                }
                continue;
            }
            let Ok(expr) = syntax::parse_expression(
                raw.tokens,
                Limits::DEFAULT.max_depth,
            ) else {
                continue;
            };
            // The first expression token follows `name =` on its
            // line. Keep spelling, quoting and multiline expressions.
            let start = source[..raw.tokens[0].start]
                .rfind('\n')
                .map_or(0, |i| i + 1);
            let definition = Some(Definition {
                text: source[start..last.end].trim_start(),
                statement: Statement::new(raw.name, expr),
            });
            if let Some(&i) = index.get(raw.name) {
                order[i] = definition;
            } else {
                index.insert(raw.name, order.len());
                order.push(definition);
            }
        }
    }
    if index.contains_key("root") {
        prune(&index, &mut order);
    }
    let mut merged = String::new();
    for definition in order.into_iter().flatten() {
        if !merged.is_empty() {
            merged.push('\n');
        }
        merged.push_str(definition.text);
    }
    merged
}

fn prune(
    index: &HashMap<&str, usize>,
    order: &mut [Option<Definition<'_>>],
) {
    // Only value statements can be orphans. Tool arguments and
    // defaults can depend on values the displayed tree never reads.
    let mut live = vec![false; order.len()];
    let mut pending = Vec::new();
    for (i, definition) in order.iter().enumerate() {
        let Some(definition) = definition else {
            continue;
        };
        let statement = &definition.statement;
        if statement.name.as_ref() == "root"
            || statement.kind != StatementKind::Value
        {
            live[i] = true;
            pending.push(i);
        }
    }
    // Traverse each statement once, even for cycles or long chains.
    // Only individual expressions (bounded by the parser) recurse.
    let mut scope = Vec::new();
    while let Some(i) = pending.pop() {
        let statement =
            &order[i].as_ref().expect("live definition").statement;
        visit_refs(&statement.expr, &mut scope, &mut |name| {
            if let Some(&j) = index.get(name)
                && !live[j]
            {
                live[j] = true;
                pending.push(j);
            }
        });
    }
    for (definition, keep) in order.iter_mut().zip(live) {
        if !keep {
            *definition = None;
        }
    }
}

fn visit_refs<'a>(
    expr: &'a Expr,
    scope: &mut Vec<&'a str>,
    visit: &mut impl FnMut(&str),
) {
    match expr {
        Expr::Ref(name) => {
            if !scope.contains(&name.as_ref()) {
                visit(name);
            }
        }
        Expr::Call {
            name,
            at: true,
            args,
        } if name.as_ref() == "Each" => {
            if let [array, Expr::Str(var), template, ..] =
                args.as_slice()
            {
                visit_refs(array, scope, visit);
                scope.push(var);
                visit_refs(template, scope, visit);
                scope.pop();
            } else {
                for arg in args {
                    visit_refs(arg, scope, visit);
                }
            }
        }
        Expr::Array(items) | Expr::Call { args: items, .. } => {
            for item in items {
                visit_refs(item, scope, visit);
            }
        }
        Expr::Object(fields) => {
            for (_, value) in fields {
                visit_refs(value, scope, visit);
            }
        }
        Expr::Unary(_, arg)
        | Expr::Member(arg, _)
        | Expr::Assign(_, arg) => {
            visit_refs(arg, scope, visit);
        }
        Expr::Binary(_, left, right) | Expr::Index(left, right) => {
            visit_refs(left, scope, visit);
            visit_refs(right, scope, visit);
        }
        Expr::Ternary(condition, yes, no) => {
            visit_refs(condition, scope, visit);
            visit_refs(yes, scope, visit);
            visit_refs(no, scope, visit);
        }
        Expr::Null
        | Expr::Str(_)
        | Expr::Num(_)
        | Expr::Bool(_)
        | Expr::State(_) => {}
    }
}
