// mod.rs: Browser-facing HTTP layer.
//
// Description:
// Declares the error rendering, the input parsing, the page data types, the
// middleware, and the handlers of the browser-facing routes. Handlers
// evaluate the possible failures of each operation in the specified order and
// call the business operations in process.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

pub mod errors;
pub mod handlers;
pub mod input;
pub mod middleware;
pub mod wire;
