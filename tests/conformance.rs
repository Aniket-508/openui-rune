//! Both levels of the OpenUI Lang conformance harness: every upstream 1.0 fixture,
//! plus the 1.1 additions in `spec_1_1_additions`. Run `cargo test --test conformance
//! -- --nocapture` to print case identifiers. No network, JS, or window required.
//!
//! tests/fixtures/1.0 is an unmodified copy of spec/fixtures/1.0 from
//! https://github.com/thesysdev/openui/tree/d347e541969ff2757e9f699977e5177bbfa3eb97
//! under the upstream MIT license copied to tests/fixtures/LICENSE.

mod common;

use std::collections::HashMap;
use std::sync::LazyLock;

use common::{Case, canonical, cases, compare, library, to_value};
use openui::{Inputs, Library, StreamParser, parse};
use openui_rune::{RenderSession, history, serialize, validation};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};

#[test]
fn official_programs() {
    let library = library();
    let mut failures = Vec::new();
    for case in cases() {
        let diffs = if case.has("validation.json") {
            validate(&case)
        } else {
            program(&case, &library)
        };
        if diffs.is_empty() {
            println!("pass L1 {}", case.id);
        } else {
            failures.push(format!("{}\n    {}", case.id, diffs.join("\n    ")));
        }
    }
    assert!(
        failures.is_empty(),
        "{} cases failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// OpenUI Lang 1.1 additions (language.md, Appendix C). Upstream ships no 1.1
/// fixtures yet, so these pin the new rules against the same test library.
#[test]
fn spec_1_1_additions() {
    let library = library();
    let eval = |source: &str| canonical(&parse(&library, source));

    // 1.2: line-based fences, code on the opener, skipped openui-js blocks,
    // and an unfenced program after a stray closer.
    for source in [
        "Say ```openui``` then:\n```openui root = Stack([t])\nt = Text(\"hi\")\n```\n```openui-js\nx = 1\n```",
        "root = Stack([t])\nt = Text(\"hi\")\n```",
    ] {
        assert_eq!(
            eval(source)["root"],
            json!({"type": "Stack", "props": {"children": [{"type": "Text", "props": {"text": "hi"}}]}}),
            "{source}"
        );
    }

    // 3.4: rounding built-ins apply to each element, nested lists included.
    let state = &eval(
        "root = Stack([])\n$r = @Round([1.234, [2.5, null]], 1)\n$f = @Floor([1.9, \"2.1\"])\n$a = @Abs(-3)",
    )["state"];
    assert_eq!(state["$r"], json!([1.2, [2.5, 0]]));
    assert_eq!(state["$f"], json!([1, 2]));
    assert_eq!(state["$a"], json!(3));

    // 5.1: expression defaults read earlier defaults and plain statements once;
    // later states, queries and library calls read as null.
    let state = &eval(
        "root = Stack([])\n$price = 100\n$tax = $price * rate\nrate = 0.18\n$early = $late\n$late = 1\n$up = @Upper(\"x\")\nq = Query(\"t\", {}, {n: 1})\n$fromQuery = q.n",
    )["state"];
    assert_eq!(state["$tax"].as_f64(), Some(18.0));
    assert_eq!(state["$early"], Json::Null);
    assert_eq!(state["$up"], Json::Null);
    assert_eq!(state["$fromQuery"], Json::Null);
}

fn validate(case: &Case) -> Vec<String> {
    let checks: Json = case.json("validation.json");
    let mut diffs = Vec::new();
    for (i, check) in checks["cases"].as_array().unwrap().iter().enumerate() {
        let error = validation::validate(&check["value"], &check["rules"]);
        if check["valid"] != error.is_none() {
            diffs.push(format!(
                "validation case {i}: expected valid={}, got {error:?}",
                check["valid"]
            ));
        }
    }
    diffs
}

fn program(case: &Case, library: &Library) -> Vec<String> {
    let expected: Json = case.json("expected.json");
    let mut diffs = Vec::new();
    let mut source = if case.has("chunks.json") {
        let chunks: Vec<String> = case.json("chunks.json");
        let mut parser = StreamParser::new(library);
        for chunk in &chunks {
            parser.push(chunk);
        }
        let streamed = canonical(&parser.finish());
        diffs.extend(
            compare(&expected, &streamed)
                .into_iter()
                .map(|d| format!("streamed {d}")),
        );
        chunks.concat()
    } else {
        case.read("input.oui")
    };
    let editing = case.has("patch.oui");
    if editing {
        source = history::merge(&source, &case.read("patch.oui"));
    }
    let document = parse(library, &source);
    let mut batch = canonical(&document);
    if editing {
        // Read column-zero declarations from the merged text, not the parser's
        // deduplicated statement table: emitting the same name twice is a bug.
        static DECL: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?m)^(\$?[A-Za-z_][A-Za-z0-9_]*)[ \t]*=").unwrap());
        batch["statements"] =
            Json::Array(DECL.captures_iter(&source).map(|c| json!(&c[1])).collect());
    }
    diffs.extend(
        compare(&expected, &batch)
            .into_iter()
            .map(|d| format!("batch {d}")),
    );
    if case.id.contains("-roundtrip-") {
        let text = serialize::rendered(&document, &Inputs::new())
            .unwrap_or_else(|e| panic!("{}: {e}", case.id));
        let result = canonical(&parse(library, &text));
        if expected["root"] != result["root"] {
            diffs.push(format!(
                "roundtrip root: expected {}, got {}",
                expected["root"], result["root"]
            ));
        }
    }
    diffs
}

#[derive(Deserialize)]
struct Replay {
    interactions: Vec<Interaction>,
    expected: Expected,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Interaction {
    Tool { tool: String, result: Json },
    Press { click: String },
    Edit { r#type: (String, String) },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Expected {
    events: Vec<Map<String, Json>>,
    #[serde(default)]
    state: Map<String, Json>,
    tool_calls: Option<Vec<Json>>,
}

#[test]
fn official_interactions() {
    let library = library();
    let mut played = 0;
    for case in cases()
        .into_iter()
        .filter(|case| case.has("interactions.json"))
    {
        replay(&case, &library);
        println!("pass L2 {}", case.id);
        played += 1;
    }
    assert!(played > 0, "no interaction fixtures found");
}

fn replay(case: &Case, library: &Library) {
    let Replay {
        interactions,
        expected,
    } = case.json("interactions.json");
    let mut tools = HashMap::new();
    let mut calls = Vec::new();
    let mut session = RenderSession::new(openui_rune::Library::from(library.clone()));
    let mut steps = interactions.into_iter().peekable();
    while let Some(Interaction::Tool { tool, result }) =
        steps.next_if(|step| matches!(step, Interaction::Tool { .. }))
    {
        tools.insert(tool, result);
    }
    session.configure_tools(tools.keys().cloned());
    assert!(
        session.replace(&case.read("input.oui")),
        "{}: rejected",
        case.id
    );
    settle(&mut session, &tools, &mut calls, &case.id);
    for step in steps {
        match step {
            Interaction::Tool { tool, result } => {
                if tools.insert(tool, result).is_none() {
                    session.configure_tools(tools.keys().cloned());
                }
            }
            Interaction::Press { click } => {
                assert!(session.press(&click), "{}: cannot press {click}", case.id);
            }
            Interaction::Edit {
                r#type: (statement, text),
            } => {
                assert!(
                    session.edit(&statement, &text),
                    "{}: cannot edit {statement}",
                    case.id
                );
            }
        }
        settle(&mut session, &tools, &mut calls, &case.id);
    }

    let events = session.drain_events();
    assert_eq!(
        events.len(),
        expected.events.len(),
        "{}: event count",
        case.id
    );
    for (i, (event, want)) in events.into_iter().zip(expected.events).enumerate() {
        let actual = serde_json::to_value(event).unwrap();
        for (key, value) in want {
            if key == "formName" && value.is_null() && actual.get(&key).is_none() {
                continue;
            }
            assert_eq!(
                actual.get(&key),
                Some(&value),
                "{}: event {i}.{key}",
                case.id
            );
        }
    }
    for (name, want) in expected.state {
        assert_eq!(
            session.state(&name),
            Some(&to_value(&want)),
            "{}: state {name}",
            case.id
        );
    }
    if let Some(want) = expected.tool_calls {
        calls.dedup();
        assert_eq!(calls, want, "{}: ordered tool calls", case.id);
    }
}

// Consume actual requests rather than inferring them from the action plan. A
// completion can release a dependent query or the next step of a mutation plan.
fn settle(
    session: &mut RenderSession,
    tools: &HashMap<String, Json>,
    calls: &mut Vec<Json>,
    id: &str,
) {
    loop {
        let pending = session.drain_tools();
        if pending.is_empty() {
            return;
        }
        for call in pending {
            assert!(calls.len() < 1024, "{id}: tool dispatch did not settle");
            let reply = tools
                .get(&call.tool)
                .unwrap_or_else(|| panic!("{id}: unconfigured tool {}", call.tool));
            calls.push(json!({ "tool": call.tool, "args": call.args }));
            assert!(
                session.complete_tool(call.id, Ok(reply.clone())),
                "{id}: stale call {}",
                call.id
            );
        }
    }
}

#[test]
fn rendered_roundtrip_preserves_named_children_bindings_and_positional_gaps() {
    let library = library();
    let document = parse(
        &library,
        r#"
root = Stack([card, card])
card = Card("Line\n\"quoted\"", [input, go])
input = Input("q", null, $q)
go = Button("Go", Action([@Set($q, "new"), @ToAssistant("Done", {ok: false})]))
$q = "initial"
"#,
    );
    let mut inputs = Inputs::new();
    inputs.set_state("$q", openui::Value::from("edited"));
    let source = serialize::rendered(&document, &inputs).unwrap();
    let reparsed = parse(&library, &source);
    let result = canonical(&reparsed);
    assert_eq!(result["errors"], json!([]));
    assert_eq!(result["root"], canonical(&document)["root"]);
    assert_eq!(result["state"]["$q"], "edited");
    let names: Vec<_> = reparsed.statements().iter().map(|s| s.name()).collect();
    assert_eq!(names, ["root", "input", "go", "card", "$q"]);
}
