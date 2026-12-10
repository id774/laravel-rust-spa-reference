// requests.rs: Request lifecycle operations and authorized queries.
//
// Description:
// Creates, edits, submits, approves, and rejects requests, and reads the
// collections and records that a caller may see. Each existing-request
// mutation locks the request row, rechecks the caller's identity, role,
// readable state, and ownership, compares the revision before the lifecycle
// state, and then writes the change, its audit record, and any notification
// intents in one PostgreSQL transaction.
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
use laravel::time::Timestamp;
use serde_json::json;

use super::{Refused, audit, notifications, operation_time};
use crate::models::{Role, Status, User};

/// The number of records on one page of a list.
pub const PER_PAGE: i64 = 20;

/// The caller of an operation, as the session identified it.
#[derive(Clone, Copy, Debug)]
pub struct Actor {
    pub id: i64,
    pub role: Role,
}

impl From<&User> for Actor {
    fn from(user: &User) -> Self {
        Self {
            id: user.id,
            role: user.role,
        }
    }
}

/// A request with the display names of its owner and the person who approved or
/// rejected it.
#[derive(Clone, Debug, db::FromRow)]
pub struct RequestRecord {
    pub id: i64,
    pub owner_id: i64,
    pub owner_name: String,
    pub title: String,
    pub description: String,
    pub status: Status,
    pub revision: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub submitted_at: Option<Timestamp>,
    pub decided_by: Option<i64>,
    pub decider_name: Option<String>,
    pub decided_at: Option<Timestamp>,
    pub rejection_reason: Option<String>,
}

/// The validated filters of a request list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filters {
    pub q: String,
    pub status: Option<Status>,
}

/// One page of an authorized collection.
#[derive(Debug)]
pub struct ListPage<T> {
    pub items: Vec<T>,
    pub page: i64,
    pub total: i64,
    pub last_page: i64,
}

/// Whether a list page is available, or the caller asked for a page beyond
/// the last one.
#[derive(Debug)]
pub enum Listing<T> {
    Page(ListPage<T>),
    BeyondLastPage(i64),
}

/// Compute the last page of a collection, which is at least 1.
#[must_use]
pub const fn last_page(total: i64) -> i64 {
    if total <= 0 {
        1
    } else {
        (total + PER_PAGE - 1) / PER_PAGE
    }
}

/// Escape the SQL wildcard characters of a title search with `!`, so that it
/// matches a literal substring.
#[must_use]
pub fn like_pattern(q: &str) -> String {
    let mut pattern = String::with_capacity(q.len() + 2);
    pattern.push('%');
    for character in q.chars() {
        if matches!(character, '!' | '%' | '_') {
            pattern.push('!');
        }
        pattern.push(character);
    }
    pattern.push('%');
    pattern
}

/// Whether the caller can read a request in the given state.
#[must_use]
pub fn readable(actor: Actor, owner_id: i64, status: Status) -> bool {
    match actor.role {
        Role::Administrator => true,
        Role::Approver => status != Status::Draft,
        Role::Requester => owner_id == actor.id,
    }
}

/// Find a request that the caller is authorized to read.
///
/// # Errors
///
/// Fails when the database can't be read.
pub async fn find_readable(actor: Actor, id: i64) -> laravel::Result<Option<RequestRecord>> {
    let role = actor.role.as_str();
    let actor_id = actor.id;

    db::query!(
        "SELECT r.id, r.owner_id, o.name AS owner_name, r.title, r.description, r.status,
                r.revision, r.created_at, r.updated_at, r.submitted_at, r.decided_by,
                d.name AS decider_name, r.decided_at, r.rejection_reason
         FROM requests r
         JOIN users o ON o.id = r.owner_id
         LEFT JOIN users d ON d.id = r.decided_by
         WHERE r.id = {id}
           AND (
               {role}::text = 'ADMINISTRATOR'
               OR ({role}::text = 'APPROVER' AND r.status <> 'DRAFT')
               OR ({role}::text = 'REQUESTER' AND r.owner_id = {actor_id})
           )"
    )
    .select_one_as()
    .await
}

/// List requests that the caller is authorized to read, ordered from the most
/// recent change.
///
/// # Errors
///
/// Fails when the database can't be read.
pub async fn list(
    actor: Actor,
    filters: &Filters,
    page: i64,
) -> laravel::Result<Listing<RequestRecord>> {
    let role = actor.role.as_str();
    let actor_id = actor.id;
    let q = filters.q.as_str();
    let pattern = like_pattern(q);
    let status = filters.status.map(Status::as_str);

    db::transaction(async |tx| {
        tx.query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .statement()
            .await?;
        let total = db::query!(
            tx,
            "SELECT count(*) FROM requests r
             WHERE (
                   {role}::text = 'ADMINISTRATOR'
                   OR ({role}::text = 'APPROVER' AND r.status <> 'DRAFT')
                   OR ({role}::text = 'REQUESTER' AND r.owner_id = {actor_id})
               )
               AND ({q}::text = '' OR r.title ILIKE {pattern}::text ESCAPE '!')
               AND ({status}::text IS NULL OR r.status = {status}::text)"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or(0);

        let last = last_page(total);
        if page > last {
            return Ok(Listing::BeyondLastPage(last));
        }
        let offset = (page - 1) * PER_PAGE;

        let items = db::query!(
            tx,
            "SELECT r.id, r.owner_id, o.name AS owner_name, r.title, r.description, r.status,
                    r.revision, r.created_at, r.updated_at, r.submitted_at, r.decided_by,
                    d.name AS decider_name, r.decided_at, r.rejection_reason
             FROM requests r
             JOIN users o ON o.id = r.owner_id
             LEFT JOIN users d ON d.id = r.decided_by
             WHERE (
                   {role}::text = 'ADMINISTRATOR'
                   OR ({role}::text = 'APPROVER' AND r.status <> 'DRAFT')
                   OR ({role}::text = 'REQUESTER' AND r.owner_id = {actor_id})
               )
               AND ({q}::text = '' OR r.title ILIKE {pattern}::text ESCAPE '!')
               AND ({status}::text IS NULL OR r.status = {status}::text)
             ORDER BY r.updated_at DESC, r.id DESC
             LIMIT {PER_PAGE} OFFSET {offset}"
        )
        .select_as::<RequestRecord>()
        .await?;

        Ok(Listing::Page(ListPage {
            items,
            page,
            total,
            last_page: last,
        }))
    })
    .await
}

/// List submitted requests that the Approver may approve or reject, ordered
/// from the earliest submission.
///
/// # Errors
///
/// Fails when the database can't be read.
pub async fn approval_queue(
    actor: Actor,
    q: &str,
    page: i64,
) -> laravel::Result<Listing<RequestRecord>> {
    let actor_id = actor.id;
    let pattern = like_pattern(q);

    db::transaction(async |tx| {
        tx.query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .statement()
            .await?;
        let total = db::query!(
            tx,
            "SELECT count(*) FROM requests r
             WHERE r.status = 'SUBMITTED' AND r.owner_id <> {actor_id}
               AND ({q}::text = '' OR r.title ILIKE {pattern}::text ESCAPE '!')"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or(0);

        let last = last_page(total);
        if page > last {
            return Ok(Listing::BeyondLastPage(last));
        }
        let offset = (page - 1) * PER_PAGE;

        let items = db::query!(
            tx,
            "SELECT r.id, r.owner_id, o.name AS owner_name, r.title, r.description, r.status,
                    r.revision, r.created_at, r.updated_at, r.submitted_at, r.decided_by,
                    d.name AS decider_name, r.decided_at, r.rejection_reason
             FROM requests r
             JOIN users o ON o.id = r.owner_id
             LEFT JOIN users d ON d.id = r.decided_by
             WHERE r.status = 'SUBMITTED' AND r.owner_id <> {actor_id}
               AND ({q}::text = '' OR r.title ILIKE {pattern}::text ESCAPE '!')
             ORDER BY r.submitted_at ASC, r.id ASC
             LIMIT {PER_PAGE} OFFSET {offset}"
        )
        .select_as::<RequestRecord>()
        .await?;

        Ok(Listing::Page(ListPage {
            items,
            page,
            total,
            last_page: last,
        }))
    })
    .await
}

/// The locked state of a request that a mutation checks.
#[derive(Clone, Debug, db::FromRow)]
pub(crate) struct LockedRequest {
    pub owner_id: i64,
    pub title: String,
    pub description: String,
    pub status: Status,
    pub revision: i64,
}

/// What a mutation requires of the caller.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Permission {
    /// The owning Requester, as for draft changes.
    Owner,
    /// An Approver who doesn't own the request, as for decisions.
    Decider,
}

/// Lock a request for update and check, in order, its existence, the
/// caller's stored role, the readable collection, the action-specific
/// permission, the revision, and the required lifecycle state.
pub(crate) async fn lock_and_check(
    tx: &mut Transaction<'_>,
    actor: Actor,
    id: i64,
    permission: Permission,
    expected_revision: i64,
    required: Status,
) -> laravel::Result<LockedRequest> {
    let locked: Option<LockedRequest> = db::query!(
        tx,
        "SELECT owner_id, title, description, status, revision
         FROM requests WHERE id = {id} FOR UPDATE"
    )
    .select_one_as()
    .await?;
    let Some(locked) = locked else {
        return Err(Refused::NotFound.into());
    };

    let actor_id = actor.id;
    let stored_role: Option<Role> = db::query!(tx, "SELECT role FROM users WHERE id = {actor_id}")
        .scalar::<Role>()
        .await?;
    let Some(stored_role) = stored_role else {
        return Err(Refused::Forbidden.into());
    };
    let current = Actor {
        id: actor.id,
        role: stored_role,
    };

    if !readable(current, locked.owner_id, locked.status) {
        return Err(Refused::NotFound.into());
    }
    let permitted = match permission {
        Permission::Owner => stored_role == Role::Requester && locked.owner_id == actor.id,
        Permission::Decider => stored_role == Role::Approver && locked.owner_id != actor.id,
    };
    if stored_role != actor.role || !permitted {
        return Err(Refused::Forbidden.into());
    }
    if locked.revision != expected_revision || locked.status != required {
        return Err(Refused::Conflict.into());
    }

    Ok(locked)
}

/// Create a draft owned by the Requester and return its ID.
///
/// # Errors
///
/// Fails with [`Refused::Forbidden`] when the caller isn't a Requester, or
/// when the database rejects the change.
pub async fn create(actor: Actor, title: &str, description: &str) -> laravel::Result<i64> {
    db::transaction(async |tx| {
        let actor_id = actor.id;
        let stored_role: Option<Role> = db::query!(tx, "SELECT role FROM users WHERE id = {actor_id} FOR SHARE")
            .scalar::<Role>()
            .await?;
        if stored_role != Some(Role::Requester) || actor.role != Role::Requester {
            return Err(Refused::Forbidden.into());
        }

        let now = operation_time(tx).await?;
        let draft = Status::Draft.as_str();
        let id = db::query!(
            tx,
            "INSERT INTO requests (owner_id, title, description, status, revision, created_at, updated_at)
             VALUES ({actor_id}, {title}, {description}, {draft}, 1, {now}, {now})
             RETURNING id"
        )
        .insert_returning_id()
        .await?
        .ok_or_else(|| laravel::Error::msg("the new request has no ID"))?;

        audit::record(
            tx,
            audit::Entry {
                request_id: id,
                actor_id,
                operation: audit::Operation::RequestCreated,
                occurred_at: now,
                revision: 1,
                from_status: None,
                to_status: Some(Status::Draft),
                changes: json!({ "title": title, "description": description }),
            },
        )
        .await?;

        Ok(id)
    })
    .await
}

/// Replace the title and description of the caller's draft.
///
/// # Errors
///
/// Fails with a [`Refused`] error when the request is missing, not
/// permitted, stale, or no longer a draft.
pub async fn update(
    actor: Actor,
    id: i64,
    revision: i64,
    title: &str,
    description: &str,
) -> laravel::Result<()> {
    db::transaction(async |tx| {
        let locked =
            lock_and_check(tx, actor, id, Permission::Owner, revision, Status::Draft).await?;
        let now = operation_time(tx).await?;
        let next = locked.revision + 1;

        let changed = db::query!(
            tx,
            "UPDATE requests
             SET title = {title}, description = {description}, revision = {next}, updated_at = {now}
             WHERE id = {id} AND revision = {revision}"
        )
        .update()
        .await?;
        expect_one(changed)?;

        audit::record(
            tx,
            audit::Entry {
                request_id: id,
                actor_id: actor.id,
                operation: audit::Operation::DraftUpdated,
                occurred_at: now,
                revision: next,
                from_status: Some(Status::Draft),
                to_status: Some(Status::Draft),
                changes: json!({
                    "before": { "title": locked.title, "description": locked.description },
                    "after": { "title": title, "description": description },
                }),
            },
        )
        .await
    })
    .await
}

/// Submit the caller's draft and create a notification intent for each
/// Approver other than the owner.
///
/// # Errors
///
/// Fails with a [`Refused`] error when the request is missing, not
/// permitted, stale, or no longer a draft. Fails without submitting when no
/// Approver can receive the notification or an intent can't be stored.
pub async fn submit(actor: Actor, id: i64, revision: i64) -> laravel::Result<()> {
    db::transaction(async |tx| {
        let locked =
            lock_and_check(tx, actor, id, Permission::Owner, revision, Status::Draft).await?;
        let title_length = locked.title.trim().chars().count();
        let description_length = locked.description.trim().chars().count();
        if !(1..=120).contains(&title_length) || !(1..=4000).contains(&description_length) {
            return Err(Refused::Conflict.into());
        }

        let now = operation_time(tx).await?;
        let next = locked.revision + 1;
        let submitted = Status::Submitted.as_str();

        let changed = db::query!(
            tx,
            "UPDATE requests
             SET status = {submitted}, submitted_at = {now}, revision = {next}, updated_at = {now}
             WHERE id = {id} AND revision = {revision}"
        )
        .update()
        .await?;
        expect_one(changed)?;

        audit::record(
            tx,
            audit::Entry {
                request_id: id,
                actor_id: actor.id,
                operation: audit::Operation::RequestSubmitted,
                occurred_at: now,
                revision: next,
                from_status: Some(Status::Draft),
                to_status: Some(Status::Submitted),
                changes: json!({}),
            },
        )
        .await?;

        let recipients = notifications::approvers_except(tx, locked.owner_id).await?;
        if recipients.is_empty() {
            return Err(laravel::Error::msg(
                "no Approver account can receive the submission notification",
            ));
        }
        let payload = notifications::payload(id, &locked.title, Status::Submitted, now, None);
        for recipient in &recipients {
            notifications::create_intent(
                tx,
                notifications::NewIntent {
                    request_id: id,
                    recipient,
                    kind: notifications::Kind::Submitted,
                    occurrence_key: notifications::revision_key(next),
                    payload: &payload,
                    at: now,
                },
            )
            .await?;
        }

        Ok(())
    })
    .await
}

/// Approve a submitted request.
///
/// # Errors
///
/// Fails with a [`Refused`] error when the request is missing, not
/// permitted, stale, or no longer submitted.
pub async fn approve(actor: Actor, id: i64, revision: i64) -> laravel::Result<()> {
    decide(actor, id, revision, None).await
}

/// Reject a submitted request with a reason.
///
/// # Errors
///
/// Fails with a [`Refused`] error when the request is missing, not
/// permitted, stale, or no longer submitted.
pub async fn reject(actor: Actor, id: i64, revision: i64, reason: &str) -> laravel::Result<()> {
    decide(actor, id, revision, Some(reason)).await
}

async fn decide(actor: Actor, id: i64, revision: i64, reason: Option<&str>) -> laravel::Result<()> {
    db::transaction(async |tx| {
        let locked = lock_and_check(
            tx,
            actor,
            id,
            Permission::Decider,
            revision,
            Status::Submitted,
        )
        .await?;
        let now = operation_time(tx).await?;
        let next = locked.revision + 1;
        let (outcome, operation, kind) = match reason {
            None => (
                Status::Approved,
                audit::Operation::RequestApproved,
                notifications::Kind::Approved,
            ),
            Some(_) => (
                Status::Rejected,
                audit::Operation::RequestRejected,
                notifications::Kind::Rejected,
            ),
        };
        let status = outcome.as_str();
        let actor_id = actor.id;

        let changed = db::query!(
            tx,
            "UPDATE requests
             SET status = {status}, decided_by = {actor_id}, decided_at = {now},
                 rejection_reason = {reason}, revision = {next}, updated_at = {now}
             WHERE id = {id} AND revision = {revision}"
        )
        .update()
        .await?;
        expect_one(changed)?;

        audit::record(
            tx,
            audit::Entry {
                request_id: id,
                actor_id,
                operation,
                occurred_at: now,
                revision: next,
                from_status: Some(Status::Submitted),
                to_status: Some(outcome),
                changes: reason.map_or_else(|| json!({}), |reason| json!({ "reason": reason })),
            },
        )
        .await?;

        notifications::cancel_pending_reminders(tx, id, now).await?;

        let owner = notifications::recipient(tx, locked.owner_id).await?;
        let payload = notifications::payload(id, &locked.title, outcome, now, reason);
        notifications::create_intent(
            tx,
            notifications::NewIntent {
                request_id: id,
                recipient: &owner,
                kind,
                occurrence_key: notifications::revision_key(next),
                payload: &payload,
                at: now,
            },
        )
        .await?;

        Ok(())
    })
    .await
}

/// Require that a guarded write changed exactly one row.
pub(crate) fn expect_one(changed: u64) -> laravel::Result<()> {
    if changed == 1 {
        Ok(())
    } else {
        Err(laravel::Error::msg(format!(
            "a guarded request update changed {changed} rows instead of one"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_page_is_at_least_one() {
        assert_eq!(last_page(0), 1);
        assert_eq!(last_page(1), 1);
        assert_eq!(last_page(20), 1);
        assert_eq!(last_page(21), 2);
    }

    #[test]
    fn like_pattern_escapes_wildcards() {
        assert_eq!(like_pattern(r"50%_off!\"), r"%50!%!_off!!\%");
    }

    #[test]
    fn readability_follows_the_role() {
        let requester = Actor {
            id: 1,
            role: Role::Requester,
        };
        let approver = Actor {
            id: 2,
            role: Role::Approver,
        };
        let administrator = Actor {
            id: 3,
            role: Role::Administrator,
        };

        assert!(readable(requester, 1, Status::Draft));
        assert!(!readable(requester, 9, Status::Submitted));
        assert!(!readable(approver, 1, Status::Draft));
        assert!(readable(approver, 1, Status::Rejected));
        assert!(readable(administrator, 1, Status::Draft));
    }
}
