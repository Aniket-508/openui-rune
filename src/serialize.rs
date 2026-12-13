//! OpenUI Lang §9.2 serialization of an evaluated tree, not its original source.

use std::collections::HashSet;
use std::mem;

use openui::{ActionStep, Document, Element, Inputs, Limits, Param, Value};

/// A rendered tree that cannot be represented as standalone OpenUI source.
#[derive(Debug, thiserror::Error)]
pub enum SerializeError {
    #[error("the document has no rendered root")]
    NoRoot,
    #[error("an object key cannot be written as an OpenUI identifier")]
    InvalidKey,
    #[error("a non-finite number cannot be written as an OpenUI literal")]
    NonFinite,
    #[error("the value has no definition in this library")]
    UnknownDefinition,
    #[error("this action requires a declaration outside the rendered tree")]
    UnsupportedAction,
    #[error("serialized tree exceeds the depth or output limit")]
    LimitExceeded,
}

type Result<T, E = SerializeError> = std::result::Result<T, E>;

/// Serialize the current render, preserving named component references and bindings.
/// Expressions (including deferred `@Set` values) are frozen at the supplied inputs.
/// Tool declarations are not part of a rendered tree, so `@Run` cannot be exported.
/// The returned source includes the current values of the document's state variables.
pub fn rendered(document: &Document, inputs: &Inputs) -> Result<String> {
    let evaluation = document.evaluate(inputs);
    let root = evaluation.root().ok_or(SerializeError::NoRoot)?;
    let mut writer = Writer {
        document,
        inputs,
        seen: HashSet::new(),
        definitions: Vec::new(),
        line: String::new(),
        remaining: Limits::DEFAULT.max_string_bytes,
    };
    writer.raw("root = ")?;
    writer.component(root, 0)?;
    let mut source = mem::take(&mut writer.line);
    for (name, default) in document.state_defaults() {
        writer.raw("\n")?;
        writer.raw(name)?;
        writer.raw(" = ")?;
        writer.value(inputs.state(name).unwrap_or(default), 0)?;
    }
    source.reserve(Limits::DEFAULT.max_string_bytes - writer.remaining - source.len());
    for definition in writer.definitions {
        source.push_str(&definition);
    }
    source.push_str(&writer.line);
    Ok(source)
}

struct Writer<'a> {
    document: &'a Document,
    inputs: &'a Inputs,
    seen: HashSet<String>,
    definitions: Vec<String>,
    line: String,
    remaining: usize,
}

impl Writer<'_> {
    fn raw(&mut self, text: &str) -> Result<()> {
        self.remaining = self
            .remaining
            .checked_sub(text.len())
            .ok_or(SerializeError::LimitExceeded)?;
        self.line.push_str(text);
        Ok(())
    }

    fn string(&mut self, text: &str) -> Result<()> {
        if text.len() > self.remaining {
            return Err(SerializeError::LimitExceeded);
        }
        // Double-quoted OpenUI strings use JSON escaping, including literal newlines.
        self.raw(&serde_json::to_string(text).expect("strings are JSON values"))
    }

    fn component(&mut self, element: &Element, depth: usize) -> Result<()> {
        let name = element.component();
        let def = self
            .document
            .library()
            .component(name)
            .ok_or(SerializeError::UnknownDefinition)?;
        self.raw(name)?;
        self.arguments(def.params(), depth, |name| {
            element
                .props()
                .iter()
                .find(|p| p.name() == name)
                .map(|p| (p.value(), p.binding()))
        })
    }

    fn arguments<'v>(
        &mut self,
        params: &[Param],
        depth: usize,
        get: impl Fn(&str) -> Option<(&'v Value, Option<&'v str>)>,
    ) -> Result<()> {
        self.raw("(")?;
        let end = params
            .iter()
            .rposition(|p| p.is_required() || get(p.name()).is_some())
            .map_or(0, |i| i + 1);
        for (i, param) in params[..end].iter().enumerate() {
            if i > 0 {
                self.raw(", ")?;
            }
            match get(param.name()) {
                Some((_, Some(binding))) => self.raw(binding)?,
                Some((value, None)) => self.value(value, depth + 1)?,
                None => self.raw("null")?,
            }
        }
        self.raw(")")
    }

    fn value(&mut self, value: &Value, depth: usize) -> Result<()> {
        if depth > Limits::DEFAULT.max_depth {
            return Err(SerializeError::LimitExceeded);
        }
        match value {
            Value::Null => self.raw("null"),
            Value::Bool(b) => self.raw(if *b { "true" } else { "false" }),
            Value::Number(n) if n.is_finite() => self.raw(&n.to_string()),
            Value::Number(_) => Err(SerializeError::NonFinite),
            Value::String(s) => self.string(s),
            Value::Array(values) => {
                self.raw("[")?;
                for (i, value) in values.iter().enumerate() {
                    if i > 0 {
                        self.raw(", ")?;
                    }
                    self.value(value, depth + 1)?;
                }
                self.raw("]")
            }
            Value::Object(map) => {
                self.raw("{")?;
                for (i, (key, value)) in map.iter().enumerate() {
                    if !key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                        || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                        || matches!(key, "true" | "false" | "null")
                    {
                        return Err(SerializeError::InvalidKey);
                    }
                    if i > 0 {
                        self.raw(", ")?;
                    }
                    self.raw(key)?;
                    self.raw(": ")?;
                    self.value(value, depth + 1)?;
                }
                self.raw("}")
            }
            Value::Element(element) => {
                let Some(name) = element.statement() else {
                    return self.component(element, depth);
                };
                self.raw(name)?;
                if !self.seen.contains(name) {
                    self.seen.insert(name.to_owned());
                    let parent = mem::take(&mut self.line);
                    self.raw("\n")?;
                    self.raw(name)?;
                    self.raw(" = ")?;
                    self.component(element, depth)?;
                    // Referenced children have now emitted their own definitions.
                    self.definitions.push(mem::replace(&mut self.line, parent));
                }
                Ok(())
            }
            Value::Action(plan) => {
                if let [step] = plan.steps() {
                    return self.step(step, depth);
                }
                self.raw("Action([")?;
                for (i, step) in plan.steps().iter().enumerate() {
                    if i > 0 {
                        self.raw(", ")?;
                    }
                    self.step(step, depth)?;
                }
                self.raw("])")
            }
        }
    }

    fn step(&mut self, step: &ActionStep, depth: usize) -> Result<()> {
        match step {
            ActionStep::ToAssistant { message, context } => {
                self.raw("@ToAssistant(")?;
                self.string(message)?;
                if let Some(context) = context {
                    self.raw(", ")?;
                    self.value(context, depth + 1)?;
                }
            }
            ActionStep::OpenUrl { url } => {
                self.raw("@OpenUrl(")?;
                self.string(url)?;
            }
            ActionStep::Set { target, value } => {
                self.raw("@Set(")?;
                self.raw(target)?;
                self.raw(", ")?;
                self.value(&self.document.resolve(value, self.inputs), depth + 1)?;
            }
            ActionStep::Reset { targets } => {
                self.raw("@Reset(")?;
                for (i, target) in targets.iter().enumerate() {
                    if i > 0 {
                        self.raw(", ")?;
                    }
                    self.raw(target)?;
                }
            }
            ActionStep::Custom { name, params } => {
                let def = self
                    .document
                    .library()
                    .action(name)
                    .ok_or(SerializeError::UnknownDefinition)?;
                self.raw("@")?;
                self.raw(name)?;
                return self.arguments(def.params(), depth, |key| {
                    params.get(key).map(|v| (v, None))
                });
            }
            _ => return Err(SerializeError::UnsupportedAction),
        }
        self.raw(")")
    }
}
