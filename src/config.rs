//! `paula.toml`: the repository's architecture declaration.
//!
//! Conventions apply without the file; it declares only what a convention cannot
//! guess. Parsing is strict (unknown keys fail) so a typo can never turn a check
//! into a silent no-op.

mod defaults;
mod load;
mod schema;

pub use defaults::{
    AdrDefaults, Defaults, DefaultsError, DocDefaults, DocsDefaults, ExperienceDefaults, Forbidden,
    NeverScanned, ProductDefaults, RustDefaults, Side,
};
pub use load::{ConfigError, FILE_NAME, VERSION, builtin, load, parse};
pub use schema::*;

#[cfg(test)]
mod tests;
