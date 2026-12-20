//! Embeddable OpenUI Lang sessions and native Rune views.
//! With the default `native` feature, start with `Renderer::default` and `Renderer::view`.
//! Disable default features for a headless [`RenderSession`] with no Rune dependencies.
//!
//! The language itself (parsing, streaming, evaluation, state, queries,
//! mutations and actions) is [`openui_lang`]; this crate mounts its pages as
//! native views and connects them to the host.
#![forbid(unsafe_code)]

mod catalog;
mod component;
pub mod history;
mod mount;
mod registry;
#[cfg(feature = "native")]
mod renderer;
mod session;
#[cfg(feature = "native")]
pub mod theme;
mod tools;
#[cfg(feature = "native")]
mod view;
#[cfg(feature = "native")]
pub use theme::theme;
#[cfg(feature = "native")]
pub use view::render;

pub use component::{ComponentDef, Param, Type};
pub use openui_lang;
pub use openui_lang::Value;
#[cfg(feature = "native")]
pub use registry::{FieldHandle, Props};
pub use registry::{Library, LibraryBuilder, RegistrationError};
#[cfg(feature = "native")]
pub use renderer::Renderer;
#[cfg(feature = "native")]
pub use rune;
#[cfg(feature = "native")]
pub use rune_kit_core as kit;
pub use session::{HostEvent, Issue, Phase, PressOutcome, RenderSession, StreamId};
pub use tools::ToolCall;
