// main.rs: Process entry point for the reference application.
//
// Description:
// Runs the configured application. Without a subcommand the process serves
// the web application. With a subcommand, such as migrate, queue:work,
// schedule:work, or one of the reference commands, it runs that console
// command. Before the selected role starts, the process validates the runtime
// configuration, and the long-lived roles also verify database readiness and
// the account invariants of the selected mode.
//
// Usage:
// laravel-rust-spa-reference
// laravel-rust-spa-reference migrate --force
// laravel-rust-spa-reference queue:work
// laravel-rust-spa-reference schedule:work
// laravel-rust-spa-reference reference:check
//
// Requirements:
// The environment variables described in doc/DETAILED_DESIGN.md section 10.1,
// a reachable PostgreSQL 17 database, and the built frontend assets.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use std::process::ExitCode;

fn main() -> ExitCode {
    let role = app::services::readiness::ProcessRole::from_args(std::env::args().skip(1));

    app::configure()
        .booted(move |_| app::services::readiness::verify_process(role))
        .run()
}
