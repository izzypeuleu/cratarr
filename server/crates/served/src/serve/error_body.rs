//! What every refusal answers (SCENARIOS-S3 T1: one named error body, from which its TypeScript is generated): its words, and
//! the three marks the page reads a refusal by, each written only where it holds, as the hand-built bodies wrote them.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;

/// A refusal's body. `error` is the words the page shows; `taken` (another name for the device, decision 0051), `fenced`
/// (another user's shared device, away from home) and `superseded` (a newer ask from the same place took its place, FB1)
/// are absent unless they hold.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(any(test, feature = "test-utils"), derive(ts_rs::TS))]
#[cfg_attr(test, ts(export))]
pub struct ErrorBody {
    pub error: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<bool>", optional))]
    pub taken: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<bool>", optional))]
    pub fenced: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(any(test, feature = "test-utils"), ts(as = "Option<bool>", optional))]
    pub superseded: bool,
}

impl ErrorBody {
    /// A refusal that says only its words.
    pub fn new(error: impl Into<String>) -> Self {
        Self { error: error.into(), ..Self::default() }
    }
}

/// A refusal answered: its status, and its body.
pub fn refused(status: StatusCode, error: impl Into<String>) -> Response {
    (status, axum::Json(ErrorBody::new(error))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Today's bodies, pinned: the words alone; a mark only where it holds.
    #[test]
    fn an_error_body_is_todays() {
        assert_eq!(serde_json::to_value(ErrorBody::new("No such preview.")).unwrap(), json!({ "error": "No such preview." }));
        let taken = ErrorBody { taken: true, ..ErrorBody::new("That name is taken.") };
        assert_eq!(serde_json::to_value(taken).unwrap(), json!({ "error": "That name is taken.", "taken": true }));
        let fenced = ErrorBody { fenced: true, ..ErrorBody::new("Away.") };
        assert_eq!(serde_json::to_value(fenced).unwrap(), json!({ "error": "Away.", "fenced": true }));
        let newer = ErrorBody { superseded: true, ..ErrorBody::new("Newer.") };
        assert_eq!(serde_json::to_value(newer).unwrap(), json!({ "error": "Newer.", "superseded": true }));
    }
}
