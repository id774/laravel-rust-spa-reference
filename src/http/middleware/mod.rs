// mod.rs: Application middleware and request context.
//
// Description:
// Declares the Inertia middleware that shares the signed-in identity, the
// ingress trust registration, and the multipart body reader of the upload
// route, and arranges the web middleware group so that CSRF failures render
// through the Inertia error page.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

mod inertia;
mod ingress;
mod multipart;

pub use self::inertia::HandleInertiaRequests;
pub use self::ingress::{ingress_trust_error, trust_ingress};
pub use self::multipart::ReadMultipart;

use std::time::Instant;

use laravel::http::middleware::PreventRequestForgery;
use laravel::http::{Middleware, MiddlewareGroup, Next, Request, Response, StatusCode};

/// Arrange the web group: the session, then the Inertia middleware and the
/// multipart reader, and finally the CSRF check, so that a CSRF failure is
/// rendered as an Inertia page without reaching a handler.
pub fn configure_web(web: &mut MiddlewareGroup) {
    web.remove::<PreventRequestForgery>();
    web.append(::laravel::inertia::middleware(HandleInertiaRequests));
    web.append(ReadMultipart);
    web.append(PreventRequestForgery::default());
}

/// Records one completion event for each HTTP response, including error
/// responses that the error handler rendered further in, and returns the
/// response unchanged.
#[derive(Clone, Copy, Debug)]
pub struct LogRequestCompletion;

impl Middleware for LogRequestCompletion {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let started = Instant::now();
        let correlation_id = request.id().map(str::to_owned);
        let method = request.method().clone();
        let response = next.run(request).await;
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let status = response.status();
        let (outcome, category) = outcome(status);
        let correlation_id = correlation_id.or_else(|| {
            response
                .headers()
                .get("x-request-id")
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
        });
        tracing::info!(
            correlation_id = correlation_id.as_deref(),
            operation = "http.request",
            method = method.as_str(),
            status = status.as_u16(),
            result = outcome,
            duration_ms,
            error.category = category,
            "HTTP request completed."
        );
        Ok(response)
    }
}

/// The result and safe failure category of an HTTP status. A redirect is an
/// HTTP outcome, not proof of a business mutation.
fn outcome(status: StatusCode) -> (&'static str, Option<&'static str>) {
    let category = match status.as_u16() {
        400 => Some("INVALID_REQUEST"),
        403 => Some("FORBIDDEN"),
        404 => Some("NOT_FOUND"),
        413 => Some("PAYLOAD_TOO_LARGE"),
        429 => Some("RATE_LIMITED"),
        503 => Some("SERVICE_UNAVAILABLE"),
        _ if status.is_client_error() => Some("HTTP_CLIENT_ERROR"),
        _ if status.is_server_error() => Some("HTTP_SERVER_ERROR"),
        _ => None,
    };
    let outcome = if status.is_informational() {
        "informational"
    } else if status.is_redirection() {
        "redirected"
    } else if status.is_client_error() {
        "rejected"
    } else if status.is_server_error() {
        "failed"
    } else {
        "completed"
    };
    (outcome, category)
}
