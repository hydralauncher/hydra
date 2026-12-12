//! Errors carry a message (`cloud_save_*` codes, the native engine's
//! reasons), plus the HTTP status and body when they come from the Hydra
//! API, for the retry policies and the UI's error mapping.

use std::fmt;

use hydra_core::api::ApiError;
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Error {
    pub message: String,
    /// The API's HTTP status.
    pub status: Option<u16>,
    pub body: Option<Value>,
    /// No response at all.
    pub transport: bool,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Error {
            message: message.into(),
            status: None,
            body: None,
            transport: false,
        }
    }

    pub fn is(&self, message: &str) -> bool {
        self.message == message
    }

    pub fn contains(&self, needle: &str) -> bool {
        self.message.contains(needle)
    }

    /// The API's `code`, else the first `cloud_save_*` token in the message.
    pub fn code(&self) -> Option<String> {
        if let Some(code) = self
            .body
            .as_ref()
            .and_then(|b| b.get("code"))
            .and_then(Value::as_str)
        {
            return Some(code.to_string());
        }
        let start = self.message.find("cloud_save_")?;
        let token: String = self.message[start..]
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
            .collect();
        Some(token)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl From<String> for Error {
    fn from(message: String) -> Self {
        Error::new(message)
    }
}

impl From<&str> for Error {
    fn from(message: &str) -> Self {
        Error::new(message)
    }
}

impl From<crate::cloud_save::error::Error> for Error {
    fn from(error: crate::cloud_save::error::Error) -> Self {
        Error::new(error.reason)
    }
}

impl From<ApiError> for Error {
    fn from(error: ApiError) -> Self {
        match &error {
            ApiError::Status { status, body } => Error {
                message: error.to_string(),
                status: Some(*status),
                body: body.clone(),
                transport: false,
            },
            ApiError::Network(message) => Error {
                message: message.clone(),
                status: None,
                body: None,
                transport: true,
            },
            ApiError::NotLoggedIn => Error::new("user not logged in"),
        }
    }
}

impl From<hydra_db::Error> for Error {
    fn from(error: hydra_db::Error) -> Self {
        Error::new(format!("cloud_save_storage_failed: {}", error.0))
    }
}

/// `bail!`-like shorthand.
pub fn fail<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::new(message))
}
