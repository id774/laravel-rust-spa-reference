// 0001_01_01_000000_create_sessions_table.rs: Framework migration for the session table.
//
// Description:
// Creates the framework-owned sessions table that the database session driver
// uses.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

laravel::session::table!();
