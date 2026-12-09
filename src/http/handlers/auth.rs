// auth.rs: Sign-in, sign-out, and the root redirect.
//
// Description:
// Signs guests in with the framework session guard. A structurally valid
// sign-in checks the native rate limiter before verifying credentials,
// records a failed verification, and clears the limiter key before the
// session is established. The limiter key combines the normalized email
// with the framework-resolved client address. Sign-out invalidates the
// session and renews the CSRF state.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::http::{IntoResponse, Redirect, Request, Response, StatusCode};
use laravel::inertia;
use laravel::rate_limit::{self, Limit};

use super::{invalid, see_other};
use crate::http::input::{self, Form};
use crate::models::User;

/// The sign-in limit per key.
pub const SIGN_IN_LIMIT: Limit = Limit::per_minute(5);

/// The generic credential error, which doesn't reveal whether an account
/// exists.
pub const CREDENTIAL_ERROR: &str = "These credentials do not match our records.";

/// The limiter key of a sign-in attempt.
#[must_use]
pub fn limiter_key(email: &str, request: &Request) -> String {
    format!("sign-in|{email}|{}", request.ip().to_canonical())
}

/// `GET /`
pub async fn root(request: Request) -> laravel::Result<Response> {
    let target = if request.user::<User>().await?.is_some() {
        "/requests"
    } else {
        "/login"
    };
    Ok(Redirect::to(target)
        .status(StatusCode::FOUND)
        .into_response())
}

/// `GET /login`
pub async fn show(request: Request) -> laravel::Result<Response> {
    if request.user::<User>().await?.is_some() {
        return Ok(Redirect::to("/requests")
            .status(StatusCode::FOUND)
            .into_response());
    }
    Ok(inertia::render("Auth/Login", ()).into_response())
}

/// `POST /login`
pub async fn login(auth: Auth<User>, request: Request) -> laravel::Result<Response> {
    if auth.check().await? {
        return Ok(see_other("/requests"));
    }

    let form = Form::read(&request);
    let mut errors = Vec::new();
    let email = input::email(&form, &mut errors);
    let password = input::password(&form, &mut errors);
    let (Some(email), Some(password)) = (email, password) else {
        return Ok(invalid(&request, "/login".to_owned(), errors));
    };

    let key = limiter_key(&email, &request);
    rate_limit::check(&key, SIGN_IN_LIMIT).await??;

    let Some(user) = auth.validate(&email, &Password::from(password)).await? else {
        rate_limit::hit(&key, SIGN_IN_LIMIT).await?;
        tracing::info!(
            operation = "sign-in",
            result = "rejected",
            "Rejected a sign-in attempt"
        );
        return Ok(invalid(
            &request,
            "/login".to_owned(),
            vec![("email", CREDENTIAL_ERROR.to_owned())],
        ));
    };

    rate_limit::clear(&key).await?;
    auth.login(&user).await?;
    tracing::info!(
        operation = "sign-in",
        result = "accepted",
        user.id = user.id,
        "Signed in"
    );

    Ok(see_other("/requests"))
}

/// `POST /logout`
pub async fn logout(auth: Auth<User>, request: Request) -> laravel::Result<Response> {
    if !auth.check().await? {
        return Ok(super::to_login(request.method()));
    }
    auth.logout().await?;
    Ok(see_other("/login"))
}
