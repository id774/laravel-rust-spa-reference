// build.rs: Cargo build script for the reference application.
//
// Description:
// Asks Cargo to rebuild the application when a database migration is added
// or changed, because the migrations are compiled into the binary.
//
// Build / Run:
// Cargo runs this script automatically during cargo build and cargo test.
//
// Requirements:
// Rust 1.99.0 with Cargo.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

fn main() {
    println!("cargo:rerun-if-changed=database/migrations");
}
