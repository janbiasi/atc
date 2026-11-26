//! atc's core: config loading, routing, browser lookup and launching.
//!
//! The router binary (`crates/atc`) is a thin wrapper around this crate, and
//! the planned config editor uses it too, so both agree on what a config
//! means (see `docs/adr/0008-rust-everywhere.md`).

pub mod browser;
pub mod config;
pub mod install;
pub mod opener;
pub mod route;
pub mod source;
pub mod update;

use std::fmt;

/// An error with a message meant for the user.
#[derive(Debug, Clone, PartialEq)]
pub struct Error(String);

impl Error {
    pub fn new(msg: impl Into<String>) -> Self {
        Error(msg.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
