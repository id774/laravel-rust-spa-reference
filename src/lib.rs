// lib.rs: Module registration for the application library named app.
//
// Description:
// Declares the application modules so that Laravel Rust discovers their
// commands, schedule, jobs, services, and configuration sections, and so
// that the integration tests can call the business operations in process.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

mod app;

pub mod config;
pub mod console;
pub mod http;
pub mod jobs;
pub mod mail;
pub mod models;
pub mod policies;
pub mod routes;
pub mod services;
pub mod testing;

pub use app::{configure, migrations};
