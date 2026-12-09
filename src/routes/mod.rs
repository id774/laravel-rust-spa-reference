// mod.rs: Route files.
//
// Description:
// Declares the browser routes, which run in the web middleware group, and
// the readiness route, which runs without session middleware.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

pub mod health;
pub mod web;
