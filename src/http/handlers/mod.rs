// mod.rs: Browser route handlers and shared response helpers.
//
// Description:
// Declares the handlers of the browser routes and the helpers that
// implement the failure precedence: the sign-in redirect for a missing
// session, the initial role check, path identifier parsing, validation
// redirects with field errors, and the mapping of business refusals to 404,
// 403, and conflict feedback.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

pub mod approvals;
pub mod attachments;
pub mod audit;
pub mod auth;
pub mod health;
pub mod requests;

use laravel::http::{IntoResponse, Method, Redirect, Request, Response, StatusCode};
use laravel::inertia::ValidationErrors;

use super::input::{FieldErrors, positive_id};
use super::wire::{Feedback, FeedbackKind};
use crate::models::{Role, User};
use crate::services::Refused;
use crate::services::requests::Actor;

/// The signed-in account, or the response that sends a guest to sign in.
pub(crate) async fn signed_in(request: &Request) -> laravel::Result<Result<User, Response>> {
    match request.user::<User>().await? {
        Some(user) => Ok(Ok(user)),
        None => Ok(Err(to_login(request.method()))),
    }
}

/// Redirect a guest to the sign-in page: 302 for a page request and 303
/// for a mutation, so that the browser never replays the mutation.
pub(crate) fn to_login(method: &Method) -> Response {
    let status = if method == Method::GET || method == Method::HEAD {
        StatusCode::FOUND
    } else {
        StatusCode::SEE_OTHER
    };
    Redirect::to("/login").status(status).into_response()
}

/// Require a role, or fail with 403.
pub(crate) fn require_role(user: &User, role: Role) -> laravel::Result<()> {
    if user.role == role {
        Ok(())
    } else {
        Err(laravel::abort(StatusCode::FORBIDDEN))
    }
}

/// Parse a path identifier, or fail with 404.
pub(crate) fn path_id(value: &str) -> laravel::Result<i64> {
    positive_id(value).ok_or_else(|| laravel::abort(StatusCode::NOT_FOUND))
}

/// A 303 redirect after a mutation.
pub(crate) fn see_other(url: impl Into<String>) -> Response {
    Redirect::to(url)
        .status(StatusCode::SEE_OTHER)
        .into_response()
}

/// Flash one-time feedback for the next page.
pub(crate) fn flash(
    request: &Request,
    kind: FeedbackKind,
    message: &str,
    reload_url: Option<String>,
) {
    if let Some(inertia) = request.inertia() {
        inertia.flash(
            "feedback",
            Feedback {
                kind,
                message: message.to_owned(),
                reload_url,
            },
        );
    }
}

/// Redirect to a form or detail page with field errors.
pub(crate) fn invalid(request: &Request, url: String, errors: FieldErrors) -> Response {
    if let Some(inertia) = request.inertia() {
        let errors: ValidationErrors = errors.into_iter().collect();
        inertia.with_errors(errors);
    }
    see_other(url)
}

/// The detail page of a request.
#[must_use]
pub(crate) fn detail_url(id: i64) -> String {
    format!("/requests/{id}")
}

/// Map the result of an operation that changes a request to its specified HTTP
/// response.
pub(crate) fn mutation_outcome(
    request: &Request,
    id: i64,
    result: laravel::Result<()>,
    success: &str,
) -> laravel::Result<Response> {
    match result {
        Ok(()) => {
            flash(request, FeedbackKind::Success, success, None);
            Ok(see_other(detail_url(id)))
        }
        Err(error) => match Refused::of(&error) {
            Some(Refused::Conflict) => Ok(conflict(request, id)),
            Some(Refused::NotFound) => Err(laravel::abort(StatusCode::NOT_FOUND)),
            Some(Refused::Forbidden) => Err(laravel::abort(StatusCode::FORBIDDEN)),
            None => Err(error),
        },
    }
}

/// Redirect to the current detail page with conflict feedback.
pub(crate) fn conflict(request: &Request, id: i64) -> Response {
    flash(
        request,
        FeedbackKind::Conflict,
        "The request changed or no longer allows this action. Review the current request before trying again.",
        Some(detail_url(id)),
    );
    see_other(detail_url(id))
}

/// The caller of a business operation.
#[must_use]
pub(crate) fn actor(user: &User) -> Actor {
    Actor::from(user)
}
