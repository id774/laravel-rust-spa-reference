// health.rs: The web readiness route.
//
// Description:
// Answers GET /up with 200 and a minimal status when the web process can
// reach its database and private storage, and with 503 otherwise. The
// response discloses no configuration or account information.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::http::{IntoResponse, Json, Response, StatusCode};
use serde_json::json;

use crate::services::readiness;

/// `GET /up`
pub async fn up() -> Response {
    match readiness::check_web().await {
        Ok(()) => (StatusCode::OK, Json(json!({ "status": "ok" }))).into_response(),
        Err(error) => {
            tracing::warn!(error.category = "NOT_READY", %error, "The readiness check failed");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "status": "unavailable" })),
            )
                .into_response()
        }
    }
}
