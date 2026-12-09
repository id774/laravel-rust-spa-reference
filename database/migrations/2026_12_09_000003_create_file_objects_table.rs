// 2026_12_09_000003_create_file_objects_table.rs: Application migration for the file object registry.
//
// Description:
// Creates the registry of private storage objects. A staging or
// pending-deletion object carries a cleanup deadline, and a live object has
// none.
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
CREATE TABLE file_objects (
    storage_key uuid PRIMARY KEY,
    state text NOT NULL,
    created_at timestamptz NOT NULL,
    cleanup_after timestamptz,
    CONSTRAINT file_objects_state_known CHECK (
        state IN ('STAGING', 'LIVE', 'DELETE_PENDING')
    ),
    CONSTRAINT file_objects_cleanup_shape CHECK (
        (state = 'LIVE' AND cleanup_after IS NULL)
        OR (state <> 'LIVE' AND cleanup_after IS NOT NULL)
    )
);

CREATE INDEX file_objects_state_cleanup_index
    ON file_objects (state, cleanup_after);
",
    )
    .unprepared()
    .await?;

    Ok(())
}
