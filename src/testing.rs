// testing.rs: Fixtures for the integration tests.
//
// Description:
// Provides fictitious accounts and records for the integration tests, which run
// against disposable PostgreSQL databases. The fixtures use the same framework
// password hashing as the provisioning commands.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::db;
use laravel::hash::{self, Password};

use crate::models::Role;

/// The password of every fixture account.
pub const PASSWORD: &str = "fixture password 1";

/// Insert an account and return its ID.
///
/// # Errors
///
/// Fails when the account can't be stored.
pub async fn account(email: &str, name: &str, role: Role, is_demo: bool) -> laravel::Result<i64> {
    let password = hash::make(&Password::from(PASSWORD)).await?;
    let role = role.as_str();
    db::query!(
        "INSERT INTO users (email, name, password, role, is_demo, created_at, updated_at)
         VALUES ({email}, {name}, {password}, {role}, {is_demo}, clock_timestamp(), clock_timestamp())
         RETURNING id"
    )
    .insert_returning_id()
    .await?
    .ok_or_else(|| laravel::Error::msg("the fixture account has no ID"))
}
