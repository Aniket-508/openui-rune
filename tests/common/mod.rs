//! Fixture schema reader and canonical comparisons adapted from
//! voxell-tech/openui-rs, crate openui 0.1.0, tests/common/mod.rs.
//! Used under the MIT license in vendor/openui/LICENSE-MIT.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use openui::{
    ActionDef, ActionStep, ComponentDef, Document, Element, FunctionDef, Inputs, Library, Param,
    Type, Value,
};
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

/// `library.json` as a [`Library`], with `@Upper` implemented as the
/// fixture README asks.
pub fn library() -> Library {
    let spec: Json = serde_json::from_str(include_str!("../fixtures/1.0/library.json")).unwrap();
    let schema = &spec["schema"];
    let mut actions: HashSet<&str> = object(&schema["actions"])
        .keys()
        .map(String::as_str)
        .collect();
    actions.extend(["ActionExpression", "OpenUrl", "ToAssistant"]);
    let reader = SchemaReader {
        components: object(&schema["properties"]),
        actions,
    };

    let mut builder = Library::builder();
    for name in object(&schema["properties"]).keys() {
        let def = &schema["$defs"][name];
        let signature = spec["components"][name]["signature"]
            .as_str()
            .unwrap_or_default();
        let mut component =
            ComponentDef::new(name, def["description"].as_str().unwrap_or_default());
        for param in reader.params(def) {
            // The schema has no binding marker; the signature prints
            // `$binding<`.
            let bindable = signature.contains(&format!("{}: $binding<", param.name()))
                || signature.contains(&format!("{}?: $binding<", param.name()));
            component = component.param(if bindable { param.bindable() } else { param });
        }
        builder = builder.component(component);
    }
    for (name, def) in object(&schema["functions"]) {
        assert_eq!(name, "Upper", "missing fixture function implementation");
        let mut function =
            FunctionDef::new(name, def["description"].as_str().unwrap_or_default(), upper);
        for param in reader.params(&def["params"]) {
            function = function.param(param);
        }
        if def.get("returns").is_some() {
            function = function.returns(reader.ty(&def["returns"]));
        }
        builder = builder.function(function);
    }
    for (name, def) in object(&schema["actions"]) {
        let mut action = ActionDef::new(name, def["description"].as_str().unwrap_or_default());
        for param in reader.params(&def["params"]) {
            action = action.param(param);
        }
        builder = builder.action(action);
    }
    if let Some(root) = spec["root"].as_str() {
        builder = builder.root(root);
    }
    builder.build().expect("library.json is a valid library")
}

/// `@Upper(text)`: the text in upper case.
fn upper(args: &openui::Map) -> Result<Value, openui::FunctionError> {
    let text = args
        .get("text")
        .map(Value::to_js_string)
        .unwrap_or_default();
    Ok(Value::from(text.to_uppercase()))
}

fn object(json: &Json) -> &JsonMap<String, Json> {
    json.as_object().expect("expected schema object")
}

/// Reads JSON Schema the way prompt.md section 2.3 describes.
struct SchemaReader<'a> {
    components: &'a JsonMap<String, Json>,
    actions: HashSet<&'a str>,
}

impl SchemaReader<'_> {
    fn params(&self, object_schema: &Json) -> Vec<Param> {
        let required = list(&object_schema["required"]);
        object_schema["properties"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(name, schema)| {
                let ty = self.ty(schema);
                let mut param = if required.iter().any(|r| r == name.as_str()) {
                    Param::required(name, ty)
                } else {
                    Param::optional(name, ty)
                };
                if let Some(default) = schema.get("default") {
                    param = param.with_default(to_value(default));
                }
                param
            })
            .collect()
    }

    fn ty(&self, schema: &Json) -> Type {
        let refs: Option<Vec<String>> = match (schema.get("$ref"), schema.get("anyOf")) {
            (Some(r), _) => Some(vec![ref_name(r)]),
            (None, Some(Json::Array(options)))
                if options.iter().all(|o| o.get("$ref").is_some()) =>
            {
                Some(options.iter().map(|o| ref_name(&o["$ref"])).collect())
            }
            _ => None,
        };
        if let Some(names) = refs {
            if names.iter().all(|n| self.components.contains_key(n)) {
                // A slot naming every component takes any component.
                return if names.len() == self.components.len() {
                    Type::component()
                } else {
                    Type::components(names)
                };
            }
            if names.iter().all(|n| self.actions.contains(n.as_str())) {
                return if names == ["ActionExpression"] {
                    Type::action()
                } else {
                    Type::actions(names)
                };
            }
            panic!("unrecognized fixture references {names:?}");
        }
        if let Some(Json::Array(options)) = schema.get("anyOf") {
            return Type::union(options.iter().map(|o| self.ty(o)));
        }
        if let Some(Json::Array(values)) = schema.get("enum") {
            return Type::one_of(values.iter().map(to_value));
        }
        match schema["type"].as_str() {
            Some("string") => Type::String,
            Some("number" | "integer") => Type::Number,
            Some("boolean") => Type::Boolean,
            Some("array") => match schema.get("items") {
                Some(items) => Type::list(self.ty(items)),
                None => Type::list(Type::Any),
            },
            Some("object") => Type::object(self.params(schema)),
            _ => Type::Any,
        }
    }
}

fn ref_name(r: &Json) -> String {
    r.as_str()
        .unwrap_or_default()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_owned()
}

pub fn to_value(json: &Json) -> Value {
    match json {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => Value::Number(n.as_f64().unwrap_or(f64::NAN)),
        Json::String(s) => Value::from(s.as_str()),
        Json::Array(items) => Value::array(items.iter().map(to_value)),
        Json::Object(map) => Value::object(map.iter().map(|(k, v)| (k.as_str(), to_value(v)))),
    }
}

/// The canonical result of a document at stream end: `root`,
/// `errors`, `unresolved`, `orphans`, `incomplete`, `state`, and
/// `errorObjects`.
pub fn canonical(document: &Document) -> Json {
    let inputs = Inputs::new();
    let evaluation = document.evaluate(&inputs);
    let diagnostics: Vec<_> = document
        .diagnostics()
        .iter()
        .chain(evaluation.diagnostics())
        .collect();
    let errors: Vec<Json> = diagnostics
        .iter()
        .map(|d| json!({ "code": d.code.as_str(), "statementId": d.statement }))
        .collect();
    let error_objects: Vec<Json> = diagnostics
        .iter()
        .map(|d| {
            json!({
                "source": d.source.as_str(),
                "code": d.code.as_str(),
                "statementId": d.statement,
                "component": d.component,
                "path": d.path,
            })
        })
        .collect();
    let state: JsonMap<String, Json> = document
        .state_defaults()
        .map(|(name, value)| (name.to_owned(), summarize(value, document, &inputs)))
        .collect();
    json!({
        "root": evaluation.root().map_or(Json::Null, |root| summarize_element(root, document, &inputs)),
        "errors": errors,
        "unresolved": document.unresolved(),
        "orphans": document.orphans(),
        "incomplete": document.is_incomplete(),
        "state": state,
        "errorObjects": error_objects,
    })
}

fn summarize(value: &Value, document: &Document, inputs: &Inputs) -> Json {
    match value {
        Value::Null => Json::Null,
        Value::Bool(b) => Json::Bool(*b),
        Value::Number(n) => number(*n),
        Value::String(s) => Json::String(s.to_string()),
        Value::Array(items) => Json::Array(
            items
                .iter()
                .map(|v| summarize(v, document, inputs))
                .collect(),
        ),
        Value::Object(map) => Json::Object(
            map.iter()
                .map(|(k, v)| (k.to_owned(), summarize(v, document, inputs)))
                .collect(),
        ),
        Value::Element(element) => summarize_element(element, document, inputs),
        Value::Action(plan) => {
            let actions: Vec<Json> = plan
                .steps()
                .iter()
                .map(|step| summarize_step(step, document, inputs))
                .collect();
            json!({ "actions": actions })
        }
    }
}

fn summarize_element(element: &Element, document: &Document, inputs: &Inputs) -> Json {
    let mut props = JsonMap::new();
    for prop in element.props() {
        let summary = match prop.binding() {
            Some(binding) => json!({ "$binding": binding }),
            None => summarize(prop.value(), document, inputs),
        };
        if !summary.is_null() {
            props.insert(prop.name().to_owned(), summary);
        }
    }
    json!({ "type": element.component(), "props": props })
}

fn summarize_step(step: &ActionStep, document: &Document, inputs: &Inputs) -> Json {
    let (action, args) = match step {
        ActionStep::ToAssistant { message, context } => {
            let mut args = vec![json!(message)];
            if let Some(context) = context {
                args.push(summarize(context, document, inputs));
            }
            ("ToAssistant".to_owned(), args)
        }
        ActionStep::OpenUrl { url } => ("OpenUrl".to_owned(), vec![json!(url)]),
        ActionStep::Set { target, value } => {
            let value = document.resolve(value, inputs);
            (
                "Set".to_owned(),
                vec![json!(target), summarize(&value, document, inputs)],
            )
        }
        ActionStep::Reset { targets } => (
            "Reset".to_owned(),
            targets.iter().map(|t| json!(t)).collect(),
        ),
        ActionStep::Run { statement, .. } => ("Run".to_owned(), vec![json!(statement)]),
        ActionStep::Custom { name, params } => {
            let def = document
                .library()
                .action(name)
                .expect("custom steps name library actions");
            let args = def
                .params()
                .iter()
                .map(|p| {
                    params
                        .get(p.name())
                        .map_or(Json::Null, |v| summarize(v, document, inputs))
                })
                .collect();
            (name.clone(), args)
        }
        other => panic!("unexpected action step {other:?}"),
    };
    json!({ "action": action, "args": args })
}

/// A number as `JSON.stringify` writes it: integers without a
/// fraction, and NaN and infinities as null.
fn number(n: f64) -> Json {
    if !n.is_finite() {
        Json::Null
    } else if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
        json!(n as i64)
    } else {
        json!(n)
    }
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
