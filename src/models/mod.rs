// mod.rs: Database models of the reference application.
//
// Description:
// Declares the account model with its role, the session guard's user
// provider, and the request lifecycle states. Business rows that the services
// read with native queries live next to the services that own them.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

mod status;
mod user;

pub use status::Status;
pub use user::{Role, User, Users};
