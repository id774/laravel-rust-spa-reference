// inertia.rs: Shared Inertia page properties.
//
// Description:
// Shares the signed-in account's identity, or null for a guest, with every
// Inertia page. The identity contains only the ID, display name, email, and
// role of the caller's own account.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::http::Request;
use laravel::inertia::{self, Props, props};
use serde_json::json;

use crate::http::wire::Identity;
use crate::models::User;

/// The application's Inertia middleware.
#[derive(Clone, Copy, Debug)]
pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;
        let identity = user.as_ref().map(Identity::from);

        Ok(props! {
            auth => json!({ "user": identity }),
        })
    }
}
