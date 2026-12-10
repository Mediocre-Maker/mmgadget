//! Pure-Rust Agent-First CLI library for `Mediocre-Maker/mmgadget`.

#![forbid(unsafe_code)]

pub mod cli;
pub mod error;
pub mod json;
pub mod manifest;
pub mod ops;
pub mod schema;
pub mod sha256;
pub mod toml_subset;
pub mod tools;
pub mod zip_writer;

pub use cli::run_cli;
