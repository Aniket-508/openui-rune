//! Fixture reader and canonical comparisons (spec/fixtures/1.0 README), read
//! from what a [`RenderSession`] parsed.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use openui_rune::RenderSession;
use openui_rune::openui_lang::{Eval, Host, Library, Map, Step, Value, parse::Parsed};
use serde_json::{Map as JsonMap, Value as Json, json};

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/1.0")
}

pub struct Case {
    pub id: String,
    path: PathBuf,
}

impl Case {
    pub fn has(&self, name: &str) -> bool {
        self.path.join(name).is_file()
    }

    pub fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path.join(name))
            .unwrap_or_else(|e| panic!("{}/{name}: {e}", self.id))
    }

    pub fn json<T: serde::de::DeserializeOwned>(&self, name: &str) -> T {
        serde_json::from_str(&self.read(name)).unwrap_or_else(|e| panic!("{}/{name}: {e}", self.id))
    }
}

pub fn cases() -> Vec<Case> {
    let root = fixtures_dir();
    let mut cases = Vec::new();
    for area in sorted_dirs(&root) {
        for path in sorted_dirs(&area) {
            let id = path
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            cases.push(Case { id, path });
        }
    }
    assert!(!cases.is_empty(), "no fixtures under {}", root.display());
    cases
}

fn sorted_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs
}

/// `library.json`, the fixtures' LibrarySpec.
pub fn library() -> openui_rune::Library {
    let spec = include_str!("../fixtures/1.0/library.json");
    openui_rune::Library::from(Library::from_text(spec).expect("library.json is a LibrarySpec"))
}

/// A session parsing with the fixture library.
pub fn session() -> RenderSession {
    RenderSession::new(library())
}

/// The page at stream end: state at its defaults, no query answered yet, and
/// `@Upper` implemented as the fixture README asks.
struct End<'a> {
    parsed: &'a Parsed,
    lib: &'a Library,
}

impl Host for End<'_> {
    fn state(&self, name: &str) -> Value {
        self.parsed.state.get(name).cloned().unwrap_or(Value::Null)
    }
    fn result(&self, name: &str) -> Value {
        if let Some(q) = self.parsed.queries.iter().find(|q| q.id == name) {
            return match &q.defaults {
                Some(d) => Eval::new(self.lib, self).eval(d, false),
                None => Value::Null,
            };
        }
        if self.parsed.mutations.iter().any(|m| m.id == name) {
            let mut m = Map::new();
            m.insert("status".into(), Value::Str("idle".into()));
            m.insert("data".into(), Value::Null);
            m.insert("error".into(), Value::Null);
            return Value::Map(m);
        }
        Value::Null
    }
    fn function(&self, name: &str, args: &Map) -> Result<Value, String> {
        match (name, args.get("text")) {
            ("Upper", Some(Value::Str(s))) => Ok(Value::Str(s.to_uppercase())),
            ("Upper", _) => Ok(Value::Str(String::new())),
            _ => Err(format!("no implementation of @{name}")),
        }
    }
}

/// The canonical result of the session's program at stream end: `root`,
/// `errors`, `unresolved`, `orphans`, `incomplete`, `state`, and `errorObjects`.
pub fn canonical(session: &RenderSession) -> Json {
    let parsed = session.runtime().parsed();
    let lib = session.runtime().library();
    let host = End { parsed, lib };
    let ev = Eval::new(lib, &host);
    let root = ev.root(parsed).map_or(Json::Null, |root| {
        summarize(&Value::Element(Box::new(root)), &ev, lib)
    });
    let problems: Vec<_> = parsed
        .errors
        .iter()
        .chain(ev.problems.borrow().iter())
        .cloned()
        .collect();
    json!({
        "root": root,
        "errors": problems.iter().map(|p| json!({"code": p.code, "statementId": p.statement_id})).collect::<Vec<_>>(),
        "unresolved": parsed.unresolved,
        "orphans": parsed.orphans,
        "incomplete": parsed.incomplete,
        "state": Value::Map(parsed.state.clone()).to_json(),
        "errorObjects": problems.iter().map(|p| serde_json::to_value(p).unwrap()).collect::<Vec<_>>(),
    })
}

fn summarize(value: &Value, ev: &Eval, lib: &Library) -> Json {
    match value {
        Value::List(items) => Json::Array(items.iter().map(|v| summarize(v, ev, lib)).collect()),
        Value::Map(map) => Json::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), summarize(v, ev, lib)))
                .collect(),
        ),
        Value::Element(element) => {
            let props: JsonMap<String, Json> = element
                .props
                .iter()
                .map(|(k, v)| (k.clone(), summarize(v, ev, lib)))
                .filter(|(_, v)| !v.is_null())
                .collect();
            json!({ "type": element.name, "props": props })
        }
        Value::Plan(plan) => {
            let actions: Vec<Json> = plan
                .steps
                .iter()
                .map(|step| summarize_step(step, ev, lib))
                .collect();
            json!({ "actions": actions })
        }
        Value::Bind(target) => json!({ "$binding": target }),
        other => other.to_json(),
    }
}

fn summarize_step(step: &Step, ev: &Eval, lib: &Library) -> Json {
    let (action, args) = match step {
        Step::ToAssistant { message, context } => {
            let mut args = vec![json!(message)];
            if let Some(context) = context {
                args.push(summarize(context, ev, lib));
            }
            ("ToAssistant", args)
        }
        Step::OpenUrl { url } => ("OpenUrl", vec![json!(url)]),
        Step::Set { target, value } => (
            "Set",
            vec![json!(target), summarize(&ev.eval(value, false), ev, lib)],
        ),
        Step::Reset { targets } => ("Reset", targets.iter().map(|t| json!(t)).collect()),
        Step::Run { statement, .. } => ("Run", vec![json!(statement)]),
        Step::Custom { name, params } => {
            let def = lib.action(name).expect("custom steps name library actions");
            let args = def
                .params
                .iter()
                .map(|p| {
                    params
                        .get(&p.name)
                        .map_or(Json::Null, |v| summarize(v, ev, lib))
                })
                .collect();
            (name.as_str(), args)
        }
    };
    json!({ "action": action, "args": args })
}

/// The README's comparison: `errors` as a multiset where an entry
/// without `statementId` matches any statement, `unresolved` and
/// `orphans` as sets, optional keys only when expected, everything
/// else exactly.
pub fn compare(expected: &Json, actual: &Json) -> Vec<String> {
    let mut diffs = Vec::new();
    let mut check = |key: &str, ok: bool| {
        if !ok {
            diffs.push(format!(
                "{key}: expected {}, got {}",
                expected[key], actual[key]
            ));
        }
    };
    check("root", expected["root"] == actual["root"]);
    let (want, got) = (list(&expected["errors"]), list(&actual["errors"]));
    check("errors", want.len() == got.len() && claims(want, got));
    check(
        "unresolved",
        as_set(&expected["unresolved"]) == as_set(&actual["unresolved"]),
    );
    check(
        "orphans",
        as_set(&expected["orphans"]) == as_set(&actual["orphans"]),
    );
    check("incomplete", expected["incomplete"] == actual["incomplete"]);
    for key in ["state", "statements"] {
        if expected.get(key).is_some() {
            check(key, expected[key] == actual[key]);
        }
    }
    if expected.get("errorObjects").is_some() {
        let (want, got) = (
            list(&expected["errorObjects"]),
            list(&actual["errorObjects"]),
        );
        check("errorObjects", claims(want, got));
    }
    diffs
}

fn list(json: &Json) -> &[Json] {
    json.as_array().map_or(&[], Vec::as_slice)
}

fn as_set(json: &Json) -> BTreeSet<&str> {
    list(json).iter().map(|v| v.as_str().unwrap()).collect()
}

/// Each expected entry claims its own actual entry that agrees on the
/// keys it lists. Entries listing more keys claim first.
fn claims(expected: &[Json], actual: &[Json]) -> bool {
    let mut pool: Vec<&Json> = actual.iter().collect();
    let mut expected: Vec<&Json> = expected.iter().collect();
    expected.sort_by_key(|e| std::cmp::Reverse(e.as_object().map_or(0, |o| o.len())));
    expected.into_iter().all(|e| {
        let agrees = |a: &&Json| {
            e.as_object()
                .is_some_and(|o| o.iter().all(|(k, v)| a.get(k).unwrap_or(&Json::Null) == v))
        };
        match pool.iter().position(agrees) {
            Some(i) => {
                pool.swap_remove(i);
                true
            }
            None => false,
        }
    })
}
