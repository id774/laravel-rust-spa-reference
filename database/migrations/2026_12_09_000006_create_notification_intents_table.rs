// 2026_12_09_000006_create_notification_intents_table.rs: Application migration for the notification outbox.
//
// Description:
// Creates the durable notification intents with their occurrence keys,
// delivery state, claim lease, and retry schedule, with constraints that
// enforce the specified field requirements for each state.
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
CREATE TABLE notification_intents (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    request_id bigint NOT NULL REFERENCES requests (id) ON DELETE RESTRICT,
    recipient_id bigint NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    recipient_email varchar(254) NOT NULL,
    kind text NOT NULL,
    occurrence_key text NOT NULL,
    payload jsonb NOT NULL,
    status text NOT NULL,
    created_at timestamptz NOT NULL,
    updated_at timestamptz NOT NULL,
    attempt_count integer NOT NULL DEFAULT 0,
    next_attempt_at timestamptz,
    dispatch_after timestamptz,
    claim_token uuid,
    claim_expires_at timestamptz,
    sent_at timestamptz,
    last_error_code text,
    CONSTRAINT notification_intents_id_positive CHECK (id > 0),
    CONSTRAINT notification_intents_kind_known CHECK (
        kind IN ('SUBMITTED', 'APPROVED', 'REJECTED', 'REMINDER')
    ),
    CONSTRAINT notification_intents_occurrence_key_shape CHECK (
        (kind = 'REMINDER' AND occurrence_key = 'first-reminder')
        OR (
            kind <> 'REMINDER'
            AND occurrence_key ~ '^revision:[1-9][0-9]*$'
        )
    ),
    CONSTRAINT notification_intents_payload_object CHECK (
        jsonb_typeof(payload) = 'object'
    ),
    CONSTRAINT notification_intents_status_known CHECK (
        status IN ('PENDING', 'PROCESSING', 'SENT', 'FAILED', 'CANCELLED')
    ),
    CONSTRAINT notification_intents_attempts_non_negative CHECK (
        attempt_count >= 0
    ),
    CONSTRAINT notification_intents_error_known CHECK (
        last_error_code IS NULL
        OR last_error_code IN (
            'SMTP_TEMPORARY',
            'SMTP_PERMANENT',
            'TRANSPORT_UNAVAILABLE',
            'INTERRUPTED'
        )
    ),
    CONSTRAINT notification_intents_status_shape CHECK (
        (
            status = 'PENDING'
            AND next_attempt_at IS NOT NULL
            AND dispatch_after IS NOT NULL
            AND claim_token IS NULL
            AND claim_expires_at IS NULL
            AND sent_at IS NULL
        )
        OR (
            status = 'PROCESSING'
            AND claim_token IS NOT NULL
            AND claim_expires_at IS NOT NULL
            AND next_attempt_at IS NULL
            AND dispatch_after IS NULL
            AND sent_at IS NULL
        )
        OR (
            status = 'SENT'
            AND sent_at IS NOT NULL
            AND claim_token IS NULL
            AND claim_expires_at IS NULL
            AND next_attempt_at IS NULL
            AND dispatch_after IS NULL
            AND last_error_code IS NULL
        )
        OR (
            status = 'FAILED'
            AND last_error_code IS NOT NULL
            AND claim_token IS NULL
            AND claim_expires_at IS NULL
            AND next_attempt_at IS NULL
            AND dispatch_after IS NULL
            AND sent_at IS NULL
        )
        OR (
            status = 'CANCELLED'
            AND claim_token IS NULL
            AND claim_expires_at IS NULL
            AND next_attempt_at IS NULL
            AND dispatch_after IS NULL
            AND sent_at IS NULL
        )
    ),
    CONSTRAINT notification_intents_times_ordered CHECK (
        created_at <= updated_at
    ),
    CONSTRAINT notification_intents_occurrence_unique
        UNIQUE (request_id, kind, occurrence_key, recipient_id)
);

CREATE INDEX notification_intents_due_index
    ON notification_intents (status, next_attempt_at, dispatch_after, id);
CREATE INDEX notification_intents_claim_index
    ON notification_intents (status, claim_expires_at, id);
",
    )
    .unprepared()
    .await?;

    Ok(())
}
