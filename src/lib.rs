//! Embeddable OpenUI Lang sessions and native Rune views.
//! Start with [`Renderer::default`] and [`Renderer::view`]. Register native views
//! with [`Library::register`] before creating a renderer. For shared Kit overlays
//! use [`render`] with [`Renderer::session`] and [`Renderer::session_mut`].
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
mod renderer;
mod session;
pub mod theme;
mod tools;
mod view;
pub use theme::theme;
pub use view::render;

pub use component::{ComponentDef, Param, Type};
pub use openui_lang;
pub use openui_lang::Value;
pub use registry::{Library, Props, RegistrationError};
pub use renderer::Renderer;
pub use rune;
pub use rune_kit_core as kit;
pub use session::{HostEvent, Issue, Phase, RenderSession, StreamId};
pub use tools::ToolCall;
