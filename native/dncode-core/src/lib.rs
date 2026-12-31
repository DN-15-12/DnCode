#![recursion_limit = "256"]
//! DnCode application core. Contains no Android or JNI code so that it can be
//! unit-tested on a Linux host.

pub mod analyzer;
pub mod api;
pub mod documents;
pub mod error;
pub mod events;
pub mod fsops;
pub mod lsp;
pub mod paths;
pub mod process;
pub mod project;
pub mod rust_project;
pub mod store;
pub mod text;
pub mod toolchain;

pub use api::Core;
