//! What a failed souvenir request means for the queued record.

use serde_json::Value;

use crate::api::ApiError;
use crate::screenshots::retry::{api_error_code, is_rejected_request};

/// Why one souvenir attempt failed.
#[derive(Clone, Debug)]
pub enum SouvenirError {
    /// An HTTP request failed: a Hydra API call or the presigned upload (a
    /// status with its body, or no response at all).
    Http(ApiError),
    /// The local screenshot is gone (ENOENT).
    MissingScreenshot,
    /// Any other error, by its message.
    Other(String),
}

impl std::fmt::Display for SouvenirError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SouvenirError::Http(error) => write!(f, "{error}"),
            SouvenirError::MissingScreenshot => f.write_str("ENOENT: screenshot missing"),
            SouvenirError::Other(message) => f.write_str(message),
        }
    }
}

impl From<ApiError> for SouvenirError {
    fn from(error: ApiError) -> Self {
        match error {
            // signed out is not an HTTP failure; its code is the message
            ApiError::NotLoggedIn => SouvenirError::Other("user not logged in".into()),
            other => SouvenirError::Http(other),
        }
    }
}

/// Which request failed: reserving the upload or sending the achievements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Authorization,
    Synchronization,
}

/// What to do with the record after a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Retry,
    ReauthorizeSameId,
    RotateIdAndReupload,
    Rebuild,
    Terminal,
    Pause,
    Abandon,
}

/// A failed attempt: its error code and what to do next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub code: String,
    pub action: Action,
}

const TERMINAL_HTTP_STATUSES: [u16; 4] = [400, 404, 409, 422];
const SOUVENIR_CONFLICT_CODE: &str = "achievements/souvenir-conflict";
pub const SOUVENIR_LIMIT_ERROR_CODE: &str = "achievements/souvenir-limit-reached";
pub const SOUVENIR_NOT_FOUND_ERROR_CODE: &str = "achievements/souvenir-not-found";
pub const GAME_NOT_FOUND_ERROR_CODE: &str = "game/not-found";
pub const SOUVENIR_SUBSCRIPTION_ERROR_CODE: &str = "subscription/active-subscription-required";
pub const CONCURRENT_UPDATE_CODE: &str = "concurrent_update";
pub const UPLOAD_INCOMPLETE_CODE: &str = "achievements/souvenir-upload-incomplete";
const MISSING_SCREENSHOT_CODE: &str = "souvenir_screenshot_missing";

/// The action for a souvenir conflict's reason.
fn recovery_by_reason(reason: &str) -> Option<Action> {
    Some(match reason {
        "reservation_not_found" | "reservation_mismatch" => Action::ReauthorizeSameId,
        "image_key_in_use" | "souvenir_payload_mismatch" => Action::RotateIdAndReupload,
        "achievement_not_found" => Action::Rebuild,
        "achievement_already_assigned" => Action::Abandon,
        CONCURRENT_UPDATE_CODE => Action::Retry,
        _ => return None,
    })
}

/// The action for an API error code.
fn recovery_by_error_code(code: &str) -> Option<Action> {
    Some(match code {
        SOUVENIR_NOT_FOUND_ERROR_CODE | GAME_NOT_FOUND_ERROR_CODE => Action::Terminal,
        SOUVENIR_SUBSCRIPTION_ERROR_CODE => Action::Pause,
        SOUVENIR_LIMIT_ERROR_CODE => Action::Abandon,
        "achievements/souvenir-upload-deleted" => Action::RotateIdAndReupload,
        "achievements/souvenir-upload-expired" => Action::ReauthorizeSameId,
        "achievements/souvenir-upload-length-mismatch" => Action::RotateIdAndReupload,
        UPLOAD_INCOMPLETE_CODE => Action::Retry,
        _ => return None,
    })
}

/// The error body when it is an object.
fn response_data(error: &SouvenirError) -> Option<&serde_json::Map<String, Value>> {
    match error {
        SouvenirError::Http(ApiError::Status {
            body: Some(body), ..
        }) => body.as_object(),
        _ => None,
    }
}

/// The body's `errorCode`, else its `code`, else its `message`.
fn response_code(data: Option<&serde_json::Map<String, Value>>) -> Option<String> {
    let data = data?;
    ["errorCode", "code", "message"]
        .iter()
        .find_map(|key| data.get(*key).filter(|v| !v.is_null()))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// The conflict's `reason`, or a response code that is a known reason.
fn conflict_reason(
    data: Option<&serde_json::Map<String, Value>>,
    response_code: Option<&str>,
) -> Option<String> {
    if let Some(reason) = data.and_then(|d| d.get("reason")).and_then(Value::as_str) {
        return Some(reason.to_string());
    }
    response_code
        .filter(|code| recovery_by_reason(code).is_some())
        .map(str::to_string)
}

/// The action for a conflict; a reservation mismatch while reserving gets a
/// new id.
fn conflict_action(reason: Option<&str>, stage: Stage) -> Action {
    if reason == Some("reservation_mismatch") && stage == Stage::Authorization {
        return Action::RotateIdAndReupload;
    }
    reason
        .map(|r| recovery_by_reason(r).unwrap_or(Action::Abandon))
        .unwrap_or(Action::Abandon)
}

/// The error code of a failed attempt.
pub fn error_code(error: &SouvenirError) -> String {
    match error {
        SouvenirError::MissingScreenshot => MISSING_SCREENSHOT_CODE.into(),
        SouvenirError::Http(error) => api_error_code(error),
        SouvenirError::Other(message) => message.clone(),
    }
}

/// Classifies a failed attempt. An answer about another client id is
/// retried.
pub fn failure(error: &SouvenirError, client_id: &str, stage: Stage) -> Failure {
    let code = error_code(error);
    let status = match error {
        SouvenirError::Http(ApiError::Status { status, .. }) => *status,
        _ => {
            return Failure {
                code,
                action: Action::Retry,
            };
        }
    };
    let data = response_data(error);
    let data_client = data.and_then(|d| d.get("clientId")).and_then(Value::as_str);
    if data_client.is_some_and(|id| id != client_id) {
        return Failure {
            code,
            action: Action::Retry,
        };
    }
    let response_code = response_code(data);
    let reason = conflict_reason(data, response_code.as_deref());
    if response_code.as_deref() == Some(SOUVENIR_CONFLICT_CODE) || reason.is_some() {
        return Failure {
            code,
            action: conflict_action(reason.as_deref(), stage),
        };
    }
    if let Some(action) = response_code.as_deref().and_then(recovery_by_error_code) {
        return Failure { code, action };
    }
    if TERMINAL_HTTP_STATUSES.contains(&status) && data_client == Some(client_id) {
        return Failure {
            code,
            action: Action::Abandon,
        };
    }
    Failure {
        code,
        action: Action::Retry,
    }
}

/// The API rejected the request: a 4xx other than 401, 408 and 429.
pub fn is_rejected(error: &SouvenirError) -> bool {
    matches!(error, SouvenirError::Http(error) if is_rejected_request(error))
}

/// A request without a response.
pub fn is_network_failure(error: &SouvenirError) -> bool {
    matches!(error, SouvenirError::Http(ApiError::Network(_)))
}
