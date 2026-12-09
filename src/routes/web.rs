// web.rs: Browser routes.
//
// Description:
// Registers the browser routes of the reference application in the web
// middleware group, static paths before overlapping parameterized paths.
// The upload route accepts a multipart body of at most 12 MiB. Unknown GET
// and HEAD paths render the Inertia 404 page through the fallback.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::http::middleware::LimitUploads;
use laravel::routing::Router;

use crate::http::handlers::{approvals, attachments, audit, auth, requests};
use crate::services::attachments::MAX_UPLOAD_BODY_BYTES;

/// Register the browser routes.
pub fn routes(route: &mut Router) {
    route.get("/", auth::root);
    route.get("/login", auth::show);
    route.post("/login", auth::login);
    route.post("/logout", auth::logout);

    route.get("/requests", requests::index);
    route.get("/requests/create", requests::create);
    route.post("/requests", requests::store);
    route.get("/requests/{requestId}", requests::show);
    route.get("/requests/{requestId}/edit", requests::edit);
    route.patch("/requests/{requestId}", requests::update);
    route.post("/requests/{requestId}/submit", requests::submit);
    route.post("/requests/{requestId}/approve", requests::approve);
    route.post("/requests/{requestId}/reject", requests::reject);

    route
        .post("/requests/{requestId}/attachments", attachments::store)
        .middleware(LimitUploads::bytes(MAX_UPLOAD_BODY_BYTES));
    route.get(
        "/requests/{requestId}/attachments/{attachmentId}",
        attachments::download,
    );
    route.delete(
        "/requests/{requestId}/attachments/{attachmentId}",
        attachments::destroy,
    );

    route.get("/approvals", approvals::index);
    route.get("/admin/audit", audit::index);

    route.fallback(async || laravel::abort(404));
}
