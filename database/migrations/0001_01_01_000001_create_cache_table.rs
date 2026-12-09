// 0001_01_01_000001_create_cache_table.rs: Framework migration for the cache tables.
//
// Description:
// Creates the framework-owned cache and cache_locks tables that the database
// cache store, and therefore the sign-in rate limiter, uses.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

laravel::cache::tables!();
