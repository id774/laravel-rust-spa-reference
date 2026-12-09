// 2026_12_09_000005_create_audit_records_table.rs: Application migration for the audit records table.
//
// Description:
// Creates the business audit history with one row per committed revision of a
// request. A trigger rejects updates and deletions, so a recorded row stays
// immutable.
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
CREATE TABLE audit_records (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    request_id bigint NOT NULL REFERENCES requests (id) ON DELETE RESTRICT,
    actor_id bigint NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    operation text NOT NULL,
    occurred_at timestamptz NOT NULL,
    revision bigint NOT NULL,
    from_status text,
    to_status text,
    changes jsonb NOT NULL,
    CONSTRAINT audit_records_id_positive CHECK (id > 0),
    CONSTRAINT audit_records_operation_known CHECK (
        operation IN (
            'REQUEST_CREATED',
            'DRAFT_UPDATED',
            'ATTACHMENT_ADDED',
            'ATTACHMENT_REMOVED',
            'REQUEST_SUBMITTED',
            'REQUEST_APPROVED',
            'REQUEST_REJECTED'
        )
    ),
    CONSTRAINT audit_records_revision_positive CHECK (revision > 0),
    CONSTRAINT audit_records_from_status_known CHECK (
        from_status IS NULL
        OR from_status IN ('DRAFT', 'SUBMITTED', 'APPROVED', 'REJECTED')
    ),
    CONSTRAINT audit_records_to_status_known CHECK (
        to_status IS NULL
        OR to_status IN ('DRAFT', 'SUBMITTED', 'APPROVED', 'REJECTED')
    ),
    CONSTRAINT audit_records_changes_object CHECK (
        jsonb_typeof(changes) = 'object'
    ),
    CONSTRAINT audit_records_request_revision_unique
        UNIQUE (request_id, revision)
);

CREATE INDEX audit_records_request_index
    ON audit_records (request_id, occurred_at, id);
CREATE INDEX audit_records_occurred_index
    ON audit_records (occurred_at, id);

CREATE FUNCTION audit_records_reject_change() RETURNS trigger
    LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'audit records are immutable';
END;
$$;

CREATE TRIGGER audit_records_immutable
    BEFORE UPDATE OR DELETE ON audit_records
    FOR EACH ROW EXECUTE FUNCTION audit_records_reject_change();
",
    )
    .unprepared()
    .await?;

    Ok(())
}
