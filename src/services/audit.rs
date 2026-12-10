// audit.rs: Business audit records.
//
// Description:
// Writes one audit record inside the transaction of each committed business
// mutation, and reads the audit history for the administrative page. The
// history is read from the stored records, never reconstructed from the
// current requests.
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

use super::requests::{ListPage, Listing, PER_PAGE, last_page};
use crate::models::Status;

/// The business operation that an audit record describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    RequestCreated,
    DraftUpdated,
    AttachmentAdded,
    AttachmentRemoved,
    RequestSubmitted,
    RequestApproved,
    RequestRejected,
}

impl Operation {
    /// The stored name of the operation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RequestCreated => "REQUEST_CREATED",
            Self::DraftUpdated => "DRAFT_UPDATED",
            Self::AttachmentAdded => "ATTACHMENT_ADDED",
            Self::AttachmentRemoved => "ATTACHMENT_REMOVED",
            Self::RequestSubmitted => "REQUEST_SUBMITTED",
            Self::RequestApproved => "REQUEST_APPROVED",
            Self::RequestRejected => "REQUEST_REJECTED",
        }
    }
}

/// A new audit record.
#[derive(Debug)]
pub struct Entry {
    pub request_id: i64,
    pub actor_id: i64,
    pub operation: Operation,
    pub occurred_at: Timestamp,
    pub revision: i64,
    pub from_status: Option<Status>,
    pub to_status: Option<Status>,
    pub changes: serde_json::Value,
}

/// Insert an audit record in the operation's transaction.
pub(crate) async fn record(tx: &mut Transaction<'_>, entry: Entry) -> laravel::Result<()> {
    let Entry {
        request_id,
        actor_id,
        operation,
        occurred_at,
        revision,
        from_status,
        to_status,
        changes,
    } = entry;
    let operation = operation.as_str();
    let from_status = from_status.map(Status::as_str);
    let to_status = to_status.map(Status::as_str);

    db::query!(
        tx,
        "INSERT INTO audit_records
             (request_id, actor_id, operation, occurred_at, revision, from_status, to_status, changes)
         VALUES ({request_id}, {actor_id}, {operation}, {occurred_at}, {revision},
                 {from_status}::text, {to_status}::text, {changes}::jsonb)"
    )
    .insert()
    .await?;

    Ok(())
}

/// A stored audit record with its actor's name.
#[derive(Clone, Debug, db::FromRow)]
pub struct AuditRecord {
    pub id: i64,
    pub request_id: i64,
    pub actor_id: i64,
    pub actor_name: String,
    pub operation: String,
    pub occurred_at: Timestamp,
    pub revision: i64,
    pub from_status: Option<String>,
    pub to_status: Option<String>,
    #[db(json)]
    pub changes: serde_json::Value,
}

/// Whether a request with this ID exists.
///
/// # Errors
///
/// Fails when the database can't be read.
pub async fn request_exists(request_id: i64) -> laravel::Result<bool> {
    Ok(db::query!("SELECT 1 FROM requests WHERE id = {request_id}")
        .select_one()
        .await?
        .is_some())
}

/// List audit records, newest first, optionally for one request.
///
/// # Errors
///
/// Fails when the database can't be read.
pub async fn list(request_id: Option<i64>, page: i64) -> laravel::Result<Listing<AuditRecord>> {
    db::transaction(async |tx| {
        tx.query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .statement()
            .await?;
        let total = db::query!(
            tx,
            "SELECT count(*) FROM audit_records
             WHERE ({request_id}::bigint IS NULL OR request_id = {request_id}::bigint)"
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
            "SELECT a.id, a.request_id, a.actor_id, u.name AS actor_name, a.operation, a.occurred_at,
                    a.revision, a.from_status, a.to_status, a.changes
             FROM audit_records a
             JOIN users u ON u.id = a.actor_id
             WHERE ({request_id}::bigint IS NULL OR a.request_id = {request_id}::bigint)
             ORDER BY a.occurred_at DESC, a.id DESC
             LIMIT {PER_PAGE} OFFSET {offset}"
        )
        .select_as::<AuditRecord>()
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
