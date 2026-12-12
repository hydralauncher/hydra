//! The engine's error: only a reason. `crate::Error` takes it over through
//! `From`.

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub reason: String,
}

impl Error {
    pub fn from_reason<S: Into<String>>(reason: S) -> Self {
        Error {
            reason: reason.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason)
    }
}

impl std::error::Error for Error {}

impl From<String> for Error {
    fn from(reason: String) -> Self {
        Error { reason }
    }
}
