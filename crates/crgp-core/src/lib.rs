#[cfg(not(unix))]
compile_error!("crgp supports Unix-like systems only");

pub mod amend;
pub mod audit;
pub mod check;
pub mod config;
pub mod error;
pub mod frontmatter;
pub mod fsx;
pub mod model;
pub mod patch;
pub mod paths;
pub mod route;
pub mod routing;
pub mod scaffold;
pub mod search;
pub mod snapshot;
pub mod text;

pub use config::{Config, Context};
pub use error::{Error, Result};

pub const SPEC_VERSION: &str = "2026-12-05";
