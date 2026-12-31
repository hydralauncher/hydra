//! Epic failures: every failure carries one of the fixed integration or
//! managed install error codes. The UI maps codes to strings.

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpicError(pub String, Option<String>);

impl EpicError {
    pub fn new(code: &str) -> Self {
        EpicError(code.to_string(), None)
    }

    pub fn with_detail(code: &str, detail: String) -> Self {
        EpicError(code.to_string(), Some(detail))
    }

    /// Legendary's own words for the log; never shown in the UI.
    pub fn detail(&self) -> Option<&str> {
        self.1.as_deref()
    }

    pub fn code(&self) -> &str {
        &self.0
    }

    pub fn is(&self, code: &str) -> bool {
        self.0 == code
    }

    pub fn cancelled() -> Self {
        EpicError::new("operation-cancelled")
    }
}

impl fmt::Display for EpicError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EpicError {}

pub type Result<T> = std::result::Result<T, EpicError>;

/// `Err(EpicError::new(code))` shorthand.
pub fn err<T>(code: &str) -> Result<T> {
    Err(EpicError::new(code))
}
