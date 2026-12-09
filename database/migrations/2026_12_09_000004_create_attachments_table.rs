// 2026_12_09_000004_create_attachments_table.rs: Application migration for the attachments table.
//
// Description:
// Creates the attachment metadata table. Each row belongs to one request and
// refers to exactly one registry object, so a referenced object can't be
// removed.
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
CREATE TABLE attachments (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    request_id bigint NOT NULL REFERENCES requests (id) ON DELETE RESTRICT,
    storage_key uuid NOT NULL
        REFERENCES file_objects (storage_key) ON DELETE RESTRICT,
    original_name varchar(255) NOT NULL,
    media_type text NOT NULL,
    size_bytes bigint NOT NULL,
    created_at timestamptz NOT NULL,
    CONSTRAINT attachments_id_positive CHECK (id > 0),
    CONSTRAINT attachments_storage_key_unique UNIQUE (storage_key),
    CONSTRAINT attachments_name_safe CHECK (
        original_name <> ''
        AND original_name NOT IN ('.', '..')
        AND original_name !~ '[/\\[:cntrl:]]'
    ),
    CONSTRAINT attachments_media_type_known CHECK (
        media_type IN ('application/pdf', 'image/png', 'image/jpeg')
    ),
    CONSTRAINT attachments_size_range CHECK (
        size_bytes BETWEEN 1 AND 10485760
    )
);

CREATE INDEX attachments_request_index ON attachments (request_id, id);
",
    )
    .unprepared()
    .await?;

    Ok(())
}
