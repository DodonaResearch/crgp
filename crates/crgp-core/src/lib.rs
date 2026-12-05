pub mod amend;
pub mod audit;
pub mod check;
pub mod config;
pub mod error;
pub mod frontmatter;
pub mod model;
pub mod patch;
pub mod paths;
pub mod route;
pub mod scaffold;
pub mod search;
pub mod text;

pub use config::{Config, Context};
pub use error::{Error, Result};

pub const SPEC_VERSION: &str = "2026-12-05";
