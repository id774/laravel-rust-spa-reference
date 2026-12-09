// errors.rs: Safe error pages and failure statuses.
//
// Description:
// Maps errors from rejected operations and storage failures to their specified
// HTTP status codes, and renders every error response of an Inertia-enabled
// route, including a failed download, as the Error page with a safe message
// and, for server failures, the request's correlation identifier.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::errors::Errors;
use laravel::http::{IntoResponse, StatusCode};
use laravel::inertia::props;

use crate::services::{Refused, StorageUnavailable};

/// Register the application's error statuses and the Error page.
pub fn configure(errors: &mut Errors) {
    errors
        .status::<StorageUnavailable>(StatusCode::SERVICE_UNAVAILABLE)
        .respond(|response, _error, request| {
            let status = response.status();
            if !(status.is_client_error() || status.is_server_error()) {
                return response;
            }
            let Some(inertia) = request.inertia() else {
                return response;
            };

            let correlation_id = status
                .is_server_error()
                .then(|| request.id().map(str::to_owned))
                .flatten();
            let props = props! {
                status => status.as_u16(),
                message => message(status),
                correlationId => correlation_id,
            };
            let mut page = (status, inertia.render("Error", props)).into_response();
            for name in ["retry-after", "allow", "x-csrf-error", "x-request-id"] {
                if let Some(value) = response.headers().get(name) {
                    page.headers_mut().insert(name, value.clone());
                }
            }
            page
        });
}

/// Map a refusal to its HTTP error.
#[must_use]
pub fn refusal_status(refused: Refused) -> StatusCode {
    match refused {
        Refused::NotFound => StatusCode::NOT_FOUND,
        Refused::Forbidden => StatusCode::FORBIDDEN,
        Refused::Conflict => StatusCode::CONFLICT,
    }
}

/// The safe message that the Error page shows for a status.
#[must_use]
pub fn message(status: StatusCode) -> &'static str {
    match status.as_u16() {
        400 => "The request is invalid. Check the address and filters, then try again.",
        403 => {
            "You do not have permission to perform this action. Reload the page before trying again."
        }
        404 => "The page or record was not found.",
        405 => "The request method is not supported.",
        413 => "The upload is too large.",
        429 => "Too many sign-in attempts. Wait before trying again.",
        503 => "A required service is unavailable. Try again later.",
        _ if status.is_server_error() => {
            "Something went wrong. Reload the page and inspect the current record before trying again."
        }
        _ => "The request could not be completed.",
    }
}
