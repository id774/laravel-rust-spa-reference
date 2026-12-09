// 2026_12_09_000001_create_users_table.rs: Application migration for the users table.
//
// Description:
// Creates the accounts table with a normalized unique email address, a
// display name, the framework password hash, one of the three roles, and the
// demo marker.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        r"
CREATE TABLE users (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    email varchar(254) NOT NULL,
    name varchar(100) NOT NULL,
    password text NOT NULL,
    role text NOT NULL,
    is_demo boolean NOT NULL,
    created_at timestamptz NOT NULL,
    updated_at timestamptz NOT NULL,
    CONSTRAINT users_id_positive CHECK (id > 0),
    CONSTRAINT users_email_unique UNIQUE (email),
    CONSTRAINT users_email_normalized CHECK (
        email = lower(email) AND email ~ '^[!-~]+$'
    ),
    CONSTRAINT users_name_present CHECK (name ~ '\S'),
    CONSTRAINT users_password_present CHECK (password <> ''),
    CONSTRAINT users_role_known CHECK (
        role IN ('REQUESTER', 'APPROVER', 'ADMINISTRATOR')
    ),
    CONSTRAINT users_times_ordered CHECK (created_at <= updated_at)
);
",
    )
    .unprepared()
    .await?;

    Ok(())
}
