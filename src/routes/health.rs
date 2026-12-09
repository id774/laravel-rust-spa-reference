// health.rs: The readiness route.
//
// Description:
// Registers GET /up outside the web middleware group, so a probe needs no
// session or cookies.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::routing::Router;

use crate::http::handlers::health;

/// Register the readiness route.
pub fn routes(route: &mut Router) {
    route.get("/up", health::up);
}
