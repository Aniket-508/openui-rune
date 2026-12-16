//! Embeddable OpenUI Lang sessions and native Rune views.
//! Start with [`Renderer::default`] and [`Renderer::view`]. Register native views
//! with [`Library::register`] before creating a renderer. For shared Kit overlays
//! use [`render`] with [`Renderer::session`] and [`Renderer::session_mut`].
#![forbid(unsafe_code)]

mod catalog;
pub mod history;
mod mount;
mod registry;
mod renderer;
pub mod serialize;
mod session;
mod tools;
pub mod validation;
mod view;
pub use view::render;

pub use openui;
pub use openui::{ComponentDef, Param, Type, Value};
pub use registry::{Library, Props, RegistrationError};
pub use renderer::Renderer;
pub use rune;
pub use rune_kit_core as kit;
pub use session::{HostEvent, Issue, Phase, RenderSession, StreamId};
pub use tools::ToolCall;

use serde_json::{Value as Json, json};

/// Convert data at the host boundary. Action plans cannot cross it as executable data.
pub fn json_value(value: &Value) -> Json {
    match value {
        Value::Bool(b) => json!(b),
        Value::Number(n) if n.fract() == 0.0 && n.abs() <= 9_007_199_254_740_991.0 => {
            json!(*n as i64)
        }
        Value::Number(n) => json!(n),
        Value::String(s) => Json::String(s.to_string()),
        Value::Array(a) => Json::Array(a.iter().map(json_value).collect()),
        Value::Object(o) => Json::Object(
            o.iter()
                .map(|(k, v)| (k.to_owned(), json_value(v)))
                .collect(),
        ),
        Value::Element(e) => {
            json!({"type": e.component(), "props": e.props().iter().map(|p| (p.name().to_owned(),json_value(p.value()))).collect::<serde_json::Map<_,_>>() })
        }
        _ => Json::Null,
    }
}

/// Convert host JSON (tool results, persisted state) into a runtime value.
pub fn runtime_value(value: &Json) -> Value {
    match value {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => Value::from(n.as_f64()),
        Json::String(s) => Value::from(s.as_str()),
        Json::Array(a) => Value::array(a.iter().map(runtime_value)),
        Json::Object(o) => Value::object(o.iter().map(|(k, v)| (k.as_str(), runtime_value(v)))),
    }
}
