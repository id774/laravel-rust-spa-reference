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

use laravel::http::MiddlewareGroup;
use laravel::http::middleware::PreventRequestForgery;

/// Arrange the web group: the session, then the Inertia middleware and the
/// multipart reader, and finally the CSRF check, so that a CSRF failure is
/// rendered as an Inertia page without reaching a handler.
pub fn configure_web(web: &mut MiddlewareGroup) {
    web.remove::<PreventRequestForgery>();
    web.append(::laravel::inertia::middleware(HandleInertiaRequests));
    web.append(ReadMultipart);
    web.append(PreventRequestForgery::default());
}
