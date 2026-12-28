//! The Horizon glue: hook handlers, shared state, argument types, chat text
//! and the resource-pack pipeline.

pub(crate) mod args;
pub(crate) mod hooks;
pub(crate) mod pack;
pub(crate) mod state;
pub(crate) mod text;

/// The pack pipeline, re-exported under the name the hooks use.
pub(crate) use pack as packglue;
