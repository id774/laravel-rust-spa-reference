// notifications.rs: Durable notification outbox, claims, and reminders.
//
// Description:
// Manages notification intents, which are created within business transactions.
// The recovery operation reserves due intents and dispatches queue jobs after
// the reservation commits, and it recovers expired claims. A job claims one due
// intent in a short transaction, sends outside any transaction, and finalizes
// the attempt with its claim token. The reminder operation creates one reminder
// occurrence per submitted request and Approver.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::db::{self, Transaction};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use super::operation_time;
use crate::models::Status;

/// The maximum number of intents or requests processed during one scan.
pub const BATCH: i64 = 100;

/// The kind of a notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Submitted,
    Approved,
    Rejected,
    Reminder,
}

impl Kind {
    /// The stored name of the kind.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Submitted => "SUBMITTED",
            Self::Approved => "APPROVED",
            Self::Rejected => "REJECTED",
            Self::Reminder => "REMINDER",
        }
    }

    /// Parse a stored name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "SUBMITTED" => Some(Self::Submitted),
            "APPROVED" => Some(Self::Approved),
            "REJECTED" => Some(Self::Rejected),
            "REMINDER" => Some(Self::Reminder),
            _ => None,
        }
    }
}

/// The safe category of a failed delivery attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureCategory {
    SmtpTemporary,
    SmtpPermanent,
    TransportUnavailable,
    Interrupted,
}

impl FailureCategory {
    /// The stored name of the category.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SmtpTemporary => "SMTP_TEMPORARY",
            Self::SmtpPermanent => "SMTP_PERMANENT",
            Self::TransportUnavailable => "TRANSPORT_UNAVAILABLE",
            Self::Interrupted => "INTERRUPTED",
        }
    }
}

/// A recipient whose ID and address an intent records.
#[derive(Clone, Debug, db::FromRow)]
pub struct Recipient {
    pub id: i64,
    pub email: String,
}

/// The Approver accounts other than the request owner.
pub(crate) async fn approvers_except(
    tx: &mut Transaction<'_>,
    owner_id: i64,
) -> laravel::Result<Vec<Recipient>> {
    db::query!(
        tx,
        "SELECT id, email FROM users WHERE role = 'APPROVER' AND id <> {owner_id} ORDER BY id"
    )
    .select_as::<Recipient>()
    .await
}

/// The account recorded in the database that receives a decision notification.
pub(crate) async fn recipient(tx: &mut Transaction<'_>, id: i64) -> laravel::Result<Recipient> {
    db::query!(tx, "SELECT id, email FROM users WHERE id = {id}")
        .select_one_as::<Recipient>()
        .await?
        .ok_or_else(|| laravel::Error::msg("the notification recipient account is missing"))
}

/// The occurrence key of a submission or decision notification.
#[must_use]
pub fn revision_key(revision: i64) -> String {
    format!("revision:{revision}")
}

/// The occurrence key of the one reminder per request and recipient.
pub const REMINDER_KEY: &str = "first-reminder";

/// The snapshot of the event that a notification describes.
#[must_use]
pub fn payload(
    request_id: i64,
    title: &str,
    status: Status,
    occurred_at: Timestamp,
    reason: Option<&str>,
) -> Value {
    json!({
        "requestId": request_id.to_string(),
        "title": title,
        "status": status.as_str(),
        "occurredAt": super::rfc3339(occurred_at),
        "reason": reason,
    })
}

/// A new pending intent.
#[derive(Debug)]
pub(crate) struct NewIntent<'a> {
    pub request_id: i64,
    pub recipient: &'a Recipient,
    pub kind: Kind,
    pub occurrence_key: String,
    pub payload: &'a Value,
    pub at: Timestamp,
}

/// Insert a pending intent in the business transaction.
pub(crate) async fn create_intent(
    tx: &mut Transaction<'_>,
    intent: NewIntent<'_>,
) -> laravel::Result<()> {
    let NewIntent {
        request_id,
        recipient,
        kind,
        occurrence_key,
        payload,
        at,
    } = intent;
    let recipient_id = recipient.id;
    let recipient_email = recipient.email.as_str();
    let kind = kind.as_str();

    db::query!(
        tx,
        "INSERT INTO notification_intents
             (request_id, recipient_id, recipient_email, kind, occurrence_key, payload, status,
              created_at, updated_at, attempt_count, next_attempt_at, dispatch_after)
         VALUES ({request_id}, {recipient_id}, {recipient_email}, {kind}, {occurrence_key},
                 {payload}::jsonb, 'PENDING', {at}, {at}, 0, {at}, {at})"
    )
    .insert()
    .await?;

    Ok(())
}

/// Cancel the request's unclaimed reminders in a decision transaction.
pub(crate) async fn cancel_pending_reminders(
    tx: &mut Transaction<'_>,
    request_id: i64,
    at: Timestamp,
) -> laravel::Result<()> {
    db::query!(
        tx,
        "UPDATE notification_intents
         SET status = 'CANCELLED', next_attempt_at = NULL, dispatch_after = NULL, updated_at = {at}
         WHERE request_id = {request_id} AND kind = 'REMINDER' AND status = 'PENDING'"
    )
    .update()
    .await?;

    Ok(())
}

/// The counts that a recovery scan reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecoveryReport {
    pub expired_claims: u64,
    pub retried: u64,
    pub failed: u64,
    pub reserved: u64,
    pub dispatched: u64,
    pub dispatch_failures: u64,
}

/// The next action after a recoverable delivery failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetryDecision {
    /// Retry after this many minutes.
    RetryAfterMinutes(i64),
    /// The cycle's three automatic attempts are exhausted.
    Exhausted,
}

/// Decide the next step after a recoverable failure on the given attempt.
#[must_use]
pub const fn retry_after(attempt: i32) -> RetryDecision {
    match attempt {
        ..=1 => RetryDecision::RetryAfterMinutes(5),
        2 => RetryDecision::RetryAfterMinutes(15),
        _ => RetryDecision::Exhausted,
    }
}

/// Recover expired claims, then reserve and dispatch due intents.
///
/// # Errors
///
/// Fails when the database can't be read or written. A failed dispatch
/// leaves the intent reserved and is counted instead.
pub async fn recover_and_dispatch() -> laravel::Result<RecoveryReport> {
    let mut report = RecoveryReport::default();

    let expired = db::query!(
        "SELECT id FROM notification_intents
         WHERE status = 'PROCESSING' AND claim_expires_at <= clock_timestamp()
         ORDER BY claim_expires_at, id
         LIMIT {BATCH}"
    )
    .select_as::<i64>()
    .await?;

    for id in expired {
        let outcome = db::transaction(async |tx| {
            let row = db::query!(
                tx,
                "SELECT attempt_count FROM notification_intents
                 WHERE id = {id} AND status = 'PROCESSING' AND claim_expires_at <= clock_timestamp()
                 FOR UPDATE SKIP LOCKED"
            )
            .scalar::<i32>()
            .await?;
            let Some(attempt) = row else {
                return Ok(None);
            };
            let now = operation_time(tx).await?;
            let decision = retry_after(attempt);
            apply_failure(tx, id, decision, FailureCategory::Interrupted, now).await?;
            Ok(Some(decision))
        })
        .await?;

        match outcome {
            Some(RetryDecision::RetryAfterMinutes(_)) => {
                report.expired_claims += 1;
                report.retried += 1;
            }
            Some(RetryDecision::Exhausted) => {
                report.expired_claims += 1;
                report.failed += 1;
            }
            None => {}
        }
        tracing::info!(intent.id = id, result = ?outcome, "Recovered an expired notification claim");
    }

    let reserved = db::transaction(async |tx| {
        let ids = db::query!(
            tx,
            "SELECT id FROM notification_intents
             WHERE status = 'PENDING'
               AND next_attempt_at <= clock_timestamp()
               AND dispatch_after <= clock_timestamp()
             ORDER BY next_attempt_at, id
             LIMIT {BATCH}
             FOR UPDATE SKIP LOCKED"
        )
        .select_as::<i64>()
        .await?;
        if !ids.is_empty() {
            db::query!(
                tx,
                "UPDATE notification_intents
                 SET dispatch_after = clock_timestamp() + interval '2 minutes',
                     updated_at = clock_timestamp()
                 WHERE id IN ({...ids})"
            )
            .update()
            .await?;
        }
        Ok(ids)
    })
    .await?;
    report.reserved = reserved.len() as u64;

    for id in reserved {
        match (crate::jobs::DeliverNotification { intent_id: id })
            .dispatch()
            .await
        {
            Ok(_) => report.dispatched += 1,
            Err(error) => {
                report.dispatch_failures += 1;
                tracing::warn!(intent.id = id, error.category = "DISPATCH_FAILED", %error, "Could not dispatch a notification job");
            }
        }
    }

    Ok(report)
}

/// Record a failed attempt on a locked intent.
async fn apply_failure(
    tx: &mut Transaction<'_>,
    id: i64,
    decision: RetryDecision,
    category: FailureCategory,
    now: Timestamp,
) -> laravel::Result<()> {
    let category = category.as_str();
    match decision {
        RetryDecision::RetryAfterMinutes(minutes) => {
            db::query!(
                tx,
                "UPDATE notification_intents
                 SET status = 'PENDING', claim_token = NULL, claim_expires_at = NULL,
                     next_attempt_at = {now}::timestamptz + make_interval(mins => {minutes}::int),
                     dispatch_after = {now}::timestamptz + make_interval(mins => {minutes}::int),
                     last_error_code = {category}, updated_at = {now}
                 WHERE id = {id}"
            )
            .update()
            .await?;
        }
        RetryDecision::Exhausted => {
            db::query!(
                tx,
                "UPDATE notification_intents
                 SET status = 'FAILED', claim_token = NULL, claim_expires_at = NULL,
                     next_attempt_at = NULL, dispatch_after = NULL,
                     last_error_code = {category}, updated_at = {now}
                 WHERE id = {id}"
            )
            .update()
            .await?;
        }
    }
    Ok(())
}

/// A claimed intent, ready for one delivery attempt.
#[derive(Clone, Debug)]
pub struct Claim {
    pub intent_id: i64,
    pub token: Uuid,
    pub attempt: i32,
    pub kind: Kind,
    pub request_id: i64,
    pub recipient_email: String,
    pub payload: Value,
}

/// The outcome of a job's attempt to claim a notification intent.
#[derive(Clone, Debug)]
pub enum ClaimOutcome {
    Claimed(Claim),
    /// The reminder's request is no longer submitted, so it was cancelled.
    Cancelled,
    /// The intent is missing, already finished, already claimed, or not due.
    Skipped,
}

#[derive(Clone, Debug, db::FromRow)]
struct IntentHead {
    kind: String,
    request_id: i64,
}

#[derive(Clone, Debug, db::FromRow)]
struct LockedIntent {
    status: String,
    attempt_count: i32,
    due: bool,
    recipient_email: String,
    #[db(json)]
    payload: Value,
}

/// Claim one due pending intent for a delivery attempt.
///
/// # Errors
///
/// Fails when the database can't be read or written.
pub async fn claim(intent_id: i64) -> laravel::Result<ClaimOutcome> {
    let head: Option<IntentHead> =
        db::query!("SELECT kind, request_id FROM notification_intents WHERE id = {intent_id}")
            .select_one_as()
            .await?;
    let Some(head) = head else {
        return Ok(ClaimOutcome::Skipped);
    };
    let Some(kind) = Kind::parse(&head.kind) else {
        return Ok(ClaimOutcome::Skipped);
    };
    let request_id = head.request_id;

    db::transaction(async |tx| {
        let still_submitted = if kind == Kind::Reminder {
            let status = db::query!(tx, "SELECT status FROM requests WHERE id = {request_id} FOR UPDATE")
                .scalar::<Status>()
                .await?;
            Some(status == Some(Status::Submitted))
        } else {
            None
        };

        let locked: Option<LockedIntent> = db::query!(
            tx,
            "SELECT status, attempt_count, COALESCE(next_attempt_at <= clock_timestamp(), false) AS due,
                    recipient_email, payload
             FROM notification_intents WHERE id = {intent_id} FOR UPDATE"
        )
        .select_one_as()
        .await?;
        let Some(locked) = locked else {
            return Ok(ClaimOutcome::Skipped);
        };
        if locked.status != "PENDING" {
            return Ok(ClaimOutcome::Skipped);
        }
        let now = operation_time(tx).await?;

        if still_submitted == Some(false) {
            db::query!(
                tx,
                "UPDATE notification_intents
                 SET status = 'CANCELLED', next_attempt_at = NULL, dispatch_after = NULL, updated_at = {now}
                 WHERE id = {intent_id}"
            )
            .update()
            .await?;
            return Ok(ClaimOutcome::Cancelled);
        }
        if !locked.due {
            return Ok(ClaimOutcome::Skipped);
        }

        let token = laravel::str::uuid();
        let attempt = locked.attempt_count + 1;
        db::query!(
            tx,
            "UPDATE notification_intents
             SET status = 'PROCESSING', claim_token = {token}, attempt_count = {attempt},
                 claim_expires_at = {now}::timestamptz + interval '2 minutes',
                 next_attempt_at = NULL, dispatch_after = NULL, updated_at = {now}
             WHERE id = {intent_id}"
        )
        .update()
        .await?;

        Ok(ClaimOutcome::Claimed(Claim {
            intent_id,
            token,
            attempt,
            kind,
            request_id,
            recipient_email: locked.recipient_email,
            payload: locked.payload,
        }))
    })
    .await
}

/// The result of one delivery attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Accepted,
    Recoverable(FailureCategory),
    Permanent(FailureCategory),
}

/// The recorded outcome of finalizing a delivery attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finalized {
    Sent,
    Retrying,
    Failed,
    /// The claim was no longer current, so nothing changed.
    Stale,
}

/// Finalize a claimed attempt, matching its claim token.
///
/// # Errors
///
/// Fails when the database can't be written. The claim then expires and the
/// recovery operation treats the attempt as interrupted.
pub async fn finalize(claim: &Claim, delivery: Delivery) -> laravel::Result<Finalized> {
    let intent_id = claim.intent_id;
    let token = claim.token;
    let attempt = claim.attempt;

    db::transaction(async |tx| {
        let current = db::query!(
            tx,
            "SELECT 1 FROM notification_intents
             WHERE id = {intent_id} AND status = 'PROCESSING' AND claim_token = {token}
             FOR UPDATE"
        )
        .select_one()
        .await?;
        if current.is_none() {
            return Ok(Finalized::Stale);
        }
        let now = operation_time(tx).await?;

        match delivery {
            Delivery::Accepted => {
                db::query!(
                    tx,
                    "UPDATE notification_intents
                     SET status = 'SENT', sent_at = {now}, claim_token = NULL, claim_expires_at = NULL,
                         last_error_code = NULL, updated_at = {now}
                     WHERE id = {intent_id}"
                )
                .update()
                .await?;
                Ok(Finalized::Sent)
            }
            Delivery::Recoverable(category) => {
                let decision = retry_after(attempt);
                apply_failure(tx, intent_id, decision, category, now).await?;
                Ok(match decision {
                    RetryDecision::RetryAfterMinutes(_) => Finalized::Retrying,
                    RetryDecision::Exhausted => Finalized::Failed,
                })
            }
            Delivery::Permanent(category) => {
                apply_failure(tx, intent_id, RetryDecision::Exhausted, category, now).await?;
                Ok(Finalized::Failed)
            }
        }
    })
    .await
}

/// The outcome of the explicit retry command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetryOutcome {
    Requeued,
    /// The reminder's request is no longer submitted, so it was cancelled.
    Cancelled,
}

/// Why the explicit retry command refused an intent.
#[derive(Debug)]
pub struct RetryRefused(pub &'static str);

impl std::fmt::Display for RetryRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for RetryRefused {}

/// Requeue one failed intent for a new delivery cycle.
///
/// # Errors
///
/// Fails with [`RetryRefused`] when the intent is missing or not failed.
pub async fn retry_failed(intent_id: i64) -> laravel::Result<RetryOutcome> {
    let head: Option<IntentHead> =
        db::query!("SELECT kind, request_id FROM notification_intents WHERE id = {intent_id}")
            .select_one_as()
            .await?;
    let Some(head) = head else {
        return Err(RetryRefused("the notification intent does not exist").into());
    };
    let request_id = head.request_id;
    let reminder = head.kind == Kind::Reminder.as_str();

    db::transaction(async |tx| {
        let still_submitted = if reminder {
            let status = db::query!(tx, "SELECT status FROM requests WHERE id = {request_id} FOR UPDATE")
                .scalar::<Status>()
                .await?;
            status == Some(Status::Submitted)
        } else {
            true
        };

        let status = db::query!(tx, "SELECT status FROM notification_intents WHERE id = {intent_id} FOR UPDATE")
            .scalar::<String>()
            .await?;
        if status.as_deref() != Some("FAILED") {
            return Err(RetryRefused("only a failed notification intent can be retried").into());
        }
        let now = operation_time(tx).await?;

        if !still_submitted {
            db::query!(
                tx,
                "UPDATE notification_intents
                 SET status = 'CANCELLED', last_error_code = NULL, updated_at = {now}
                 WHERE id = {intent_id}"
            )
            .update()
            .await?;
            return Ok(RetryOutcome::Cancelled);
        }

        db::query!(
            tx,
            "UPDATE notification_intents
             SET status = 'PENDING', attempt_count = 0, next_attempt_at = {now}, dispatch_after = {now},
                 claim_token = NULL, claim_expires_at = NULL, last_error_code = NULL, updated_at = {now}
             WHERE id = {intent_id}"
        )
        .update()
        .await?;
        Ok(RetryOutcome::Requeued)
    })
    .await
}

/// One intent as the status command reports it.
#[derive(Clone, Debug, db::FromRow)]
pub struct IntentStatus {
    pub id: i64,
    pub request_id: i64,
    pub kind: String,
    pub recipient_id: i64,
    pub status: String,
    pub attempt_count: i32,
    pub next_attempt_at: Option<Timestamp>,
    pub last_error_code: Option<String>,
}

/// List intents, newest first.
///
/// # Errors
///
/// Fails when the database can't be read.
pub async fn statuses(status: Option<&str>, limit: i64) -> laravel::Result<Vec<IntentStatus>> {
    db::query!(
        "SELECT id, request_id, kind, recipient_id, status, attempt_count, next_attempt_at, last_error_code
         FROM notification_intents
         WHERE ({status}::text IS NULL OR status = {status}::text)
         ORDER BY id DESC
         LIMIT {limit}"
    )
    .select_as::<IntentStatus>()
    .await
}

/// The counts that a reminder scan reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReminderReport {
    pub requests: u64,
    pub created: u64,
}

#[derive(Clone, Debug, db::FromRow)]
struct DueRequest {
    id: i64,
    submitted_at: Timestamp,
}

/// Create reminder intents that do not yet exist for submitted requests whose
/// waiting period has elapsed.
///
/// # Errors
///
/// Fails when the database can't be read or written.
pub async fn create_reminders(after_seconds: i64) -> laravel::Result<ReminderReport> {
    let mut report = ReminderReport::default();
    let mut cursor: Option<(Timestamp, i64)> = None;

    loop {
        let after_at = cursor.map(|(at, _)| at);
        let after_id = cursor.map_or(0, |(_, id)| id);
        let due = db::query!(
            "SELECT r.id, r.submitted_at FROM requests r
             WHERE r.status = 'SUBMITTED'
               AND r.submitted_at <= clock_timestamp() - make_interval(secs => {after_seconds}::double precision)
               AND ({after_at}::timestamptz IS NULL
                    OR (r.submitted_at, r.id) > ({after_at}::timestamptz, {after_id}::bigint))
               AND EXISTS (
                   SELECT 1 FROM users u
                   WHERE u.role = 'APPROVER' AND u.id <> r.owner_id
                     AND NOT EXISTS (
                         SELECT 1 FROM notification_intents n
                         WHERE n.request_id = r.id AND n.kind = 'REMINDER'
                           AND n.occurrence_key = 'first-reminder' AND n.recipient_id = u.id
                     )
               )
             ORDER BY r.submitted_at, r.id
             LIMIT {BATCH}"
        )
        .select_as::<DueRequest>()
        .await?;

        let Some(last) = due.last() else {
            break;
        };
        cursor = Some((last.submitted_at, last.id));
        let full = due.len() as i64 == BATCH;

        for request in due {
            let created = remind(request.id, after_seconds).await?;
            report.requests += 1;
            report.created += created;
        }
        if !full {
            break;
        }
    }

    Ok(report)
}

#[derive(Clone, Debug, db::FromRow)]
struct ReminderSubject {
    owner_id: i64,
    title: String,
    eligible: bool,
}

async fn remind(request_id: i64, after_seconds: i64) -> laravel::Result<u64> {
    db::transaction(async |tx| {
        let subject: Option<ReminderSubject> = db::query!(
            tx,
            "SELECT owner_id, title,
                    status = 'SUBMITTED'
                    AND submitted_at <= clock_timestamp() - make_interval(secs => {after_seconds}::double precision)
                    AS eligible
             FROM requests WHERE id = {request_id} FOR UPDATE"
        )
        .select_one_as()
        .await?;
        let Some(subject) = subject.filter(|subject| subject.eligible) else {
            return Ok(0);
        };

        let now = operation_time(tx).await?;
        let payload = payload(request_id, &subject.title, Status::Submitted, now, None);
        let owner_id = subject.owner_id;
        let created = db::query!(
            tx,
            "INSERT INTO notification_intents
                 (request_id, recipient_id, recipient_email, kind, occurrence_key, payload, status,
                  created_at, updated_at, attempt_count, next_attempt_at, dispatch_after)
             SELECT {request_id}, u.id, u.email, 'REMINDER', 'first-reminder', {payload}::jsonb, 'PENDING',
                    {now}, {now}, 0, {now}, {now}
             FROM users u
             WHERE u.role = 'APPROVER' AND u.id <> {owner_id}
             ORDER BY u.id
             ON CONFLICT (request_id, kind, occurrence_key, recipient_id) DO NOTHING"
        )
        .insert()
        .await?
        .rows_affected();

        Ok(created)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_follow_the_bounded_schedule() {
        assert_eq!(retry_after(1), RetryDecision::RetryAfterMinutes(5));
        assert_eq!(retry_after(2), RetryDecision::RetryAfterMinutes(15));
        assert_eq!(retry_after(3), RetryDecision::Exhausted);
    }

    #[test]
    fn occurrence_keys_have_the_specified_shape() {
        assert_eq!(revision_key(3), "revision:3");
        assert_eq!(REMINDER_KEY, "first-reminder");
    }
}
