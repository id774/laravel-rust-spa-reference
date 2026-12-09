// 2026_12_09_000002_create_requests_table.rs: Application migration for the requests table.
//
// Description:
// Creates the request table with its lifecycle state, revision token,
// submission and decision information, and the CHECK constraints that enforce
// the required field values and timestamps for each state.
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
CREATE TABLE requests (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    owner_id bigint NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    title varchar(120) NOT NULL,
    description varchar(4000) NOT NULL,
    status text NOT NULL,
    revision bigint NOT NULL,
    created_at timestamptz NOT NULL,
    updated_at timestamptz NOT NULL,
    submitted_at timestamptz,
    decided_by bigint REFERENCES users (id) ON DELETE RESTRICT,
    decided_at timestamptz,
    rejection_reason varchar(1000),
    CONSTRAINT requests_id_positive CHECK (id > 0),
    CONSTRAINT requests_title_present CHECK (title ~ '\S'),
    CONSTRAINT requests_description_present CHECK (description ~ '\S'),
    CONSTRAINT requests_status_known CHECK (
        status IN ('DRAFT', 'SUBMITTED', 'APPROVED', 'REJECTED')
    ),
    CONSTRAINT requests_revision_positive CHECK (revision > 0),
    CONSTRAINT requests_state_shape CHECK (
        (
            status = 'DRAFT'
            AND submitted_at IS NULL
            AND decided_by IS NULL
            AND decided_at IS NULL
            AND rejection_reason IS NULL
        )
        OR (
            status = 'SUBMITTED'
            AND submitted_at IS NOT NULL
            AND decided_by IS NULL
            AND decided_at IS NULL
            AND rejection_reason IS NULL
        )
        OR (
            status = 'APPROVED'
            AND submitted_at IS NOT NULL
            AND decided_by IS NOT NULL
            AND decided_at IS NOT NULL
            AND rejection_reason IS NULL
        )
        OR (
            status = 'REJECTED'
            AND submitted_at IS NOT NULL
            AND decided_by IS NOT NULL
            AND decided_at IS NOT NULL
            AND rejection_reason IS NOT NULL
            AND rejection_reason ~ '\S'
        )
    ),
    CONSTRAINT requests_decider_not_owner CHECK (
        decided_by IS NULL OR decided_by <> owner_id
    ),
    CONSTRAINT requests_times_ordered CHECK (
        created_at <= updated_at
        AND (
            submitted_at IS NULL
            OR (submitted_at >= created_at AND submitted_at <= updated_at)
        )
        AND (
            decided_at IS NULL
            OR (decided_at >= submitted_at AND decided_at <= updated_at)
        )
    )
);

CREATE INDEX requests_owner_updated_index
    ON requests (owner_id, updated_at, id);
CREATE INDEX requests_status_updated_index
    ON requests (status, updated_at, id);
CREATE INDEX requests_status_submitted_index
    ON requests (status, submitted_at, id);
",
    )
    .unprepared()
    .await?;

    Ok(())
}
