// mod.rs: Reusable authorization rules.
//
// Description:
// Exposes the role and ownership rules that the handlers and the
// transactional operations share, so that both enforce the same rules for
// reading records and performing actions.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

pub use crate::services::requests::readable;
