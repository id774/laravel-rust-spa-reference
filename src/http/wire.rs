// wire.rs: Page property types sent to the browser.
//
// Description:
// Defines the camelCase wire types of the Inertia pages. IDs and revisions are
// decimal strings, and times are UTC RFC 3339 strings. Fields with no value are
// represented explicitly as null when their types permit it. The types carry
// only the fields that a page needs and never a password hash, session, storage
// key, private path, or outbox payload.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use serde::Serialize;
use serde_json::Value;

use crate::models::{Status, User};
use crate::services::attachments::AttachmentRecord;
use crate::services::audit::AuditRecord;
use crate::services::requests::{Actor as Caller, ListPage, PER_PAGE, RequestRecord};
use crate::services::rfc3339;

/// The signed-in account.
#[derive(Clone, Debug, Serialize)]
pub struct Identity {
    pub id: String,
    pub name: String,
    pub email: String,
    pub role: &'static str,
}

impl From<&User> for Identity {
    fn from(user: &User) -> Self {
        Self {
            id: user.id.to_string(),
            name: user.name.clone(),
            email: user.email.clone(),
            role: user.role.as_str(),
        }
    }
}

/// An account that acted on a record.
#[derive(Clone, Debug, Serialize)]
pub struct Actor {
    pub id: String,
    pub name: String,
}

/// A request in a list.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestSummary {
    pub id: String,
    pub title: String,
    pub status: Status,
    pub owner: Actor,
    pub revision: String,
    pub created_at: String,
    pub updated_at: String,
    pub submitted_at: Option<String>,
    pub decided_at: Option<String>,
}

impl From<&RequestRecord> for RequestSummary {
    fn from(record: &RequestRecord) -> Self {
        Self {
            id: record.id.to_string(),
            title: record.title.clone(),
            status: record.status,
            owner: Actor {
                id: record.owner_id.to_string(),
                name: record.owner_name.clone(),
            },
            revision: record.revision.to_string(),
            created_at: rfc3339(record.created_at),
            updated_at: rfc3339(record.updated_at),
            submitted_at: record.submitted_at.map(rfc3339),
            decided_at: record.decided_at.map(rfc3339),
        }
    }
}

/// The decision of an approved or rejected request.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub actor: Actor,
    pub decided_at: String,
    pub reason: Option<String>,
}

/// An available attachment.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: String,
    pub name: String,
    pub media_type: String,
    pub size: i64,
    pub created_at: String,
    pub download_url: String,
}

impl From<&AttachmentRecord> for Attachment {
    fn from(record: &AttachmentRecord) -> Self {
        Self {
            id: record.id.to_string(),
            name: record.original_name.clone(),
            media_type: record.media_type.clone(),
            size: record.size_bytes,
            created_at: rfc3339(record.created_at),
            download_url: format!("/requests/{}/attachments/{}", record.request_id, record.id),
        }
    }
}

/// A request with its description, decision, and attachments.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestDetail {
    #[serde(flatten)]
    pub summary: RequestSummary,
    pub description: String,
    pub decision: Option<Decision>,
    pub attachments: Vec<Attachment>,
}

impl RequestDetail {
    /// Build the detail of a readable request.
    #[must_use]
    pub fn new(record: &RequestRecord, attachments: &[AttachmentRecord]) -> Self {
        let decision = match (record.decided_by, &record.decider_name, record.decided_at) {
            (Some(id), Some(name), Some(at)) => Some(Decision {
                actor: Actor {
                    id: id.to_string(),
                    name: name.clone(),
                },
                decided_at: rfc3339(at),
                reason: record.rejection_reason.clone(),
            }),
            _ => None,
        };
        Self {
            summary: RequestSummary::from(record),
            description: record.description.clone(),
            decision,
            attachments: attachments.iter().map(Attachment::from).collect(),
        }
    }
}

/// The actions available on the detail page. These values guide the user
/// interface. The server verifies permission for every operation that changes a
/// record.
#[derive(Clone, Copy, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Actions {
    pub edit: bool,
    pub submit: bool,
    pub add_attachment: bool,
    pub remove_attachment: bool,
    pub approve: bool,
    pub reject: bool,
}

impl Actions {
    /// The actions available to a caller on a readable request.
    #[must_use]
    pub fn for_caller(caller: Caller, record: &RequestRecord) -> Self {
        use crate::models::Role;

        let owns_draft = caller.role == Role::Requester
            && record.owner_id == caller.id
            && record.status == Status::Draft;
        let decides = caller.role == Role::Approver
            && record.owner_id != caller.id
            && record.status == Status::Submitted;
        Self {
            edit: owns_draft,
            submit: owns_draft,
            add_attachment: owns_draft,
            remove_attachment: owns_draft,
            approve: decides,
            reject: decides,
        }
    }
}

/// The pagination of a list.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageInfo {
    pub page: i64,
    pub per_page: i64,
    pub total: i64,
    pub last_page: i64,
}

impl PageInfo {
    /// Pagination information for the current page.
    #[must_use]
    pub const fn of<T>(page: &ListPage<T>) -> Self {
        Self {
            page: page.page,
            per_page: PER_PAGE,
            total: page.total,
            last_page: page.last_page,
        }
    }
}

/// The filters of a request list.
#[derive(Clone, Debug, Serialize)]
pub struct RequestFilters {
    pub q: String,
    pub status: Option<Status>,
}

/// An administrative audit entry.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub id: String,
    pub request_id: String,
    pub actor: Actor,
    pub operation: String,
    pub occurred_at: String,
    pub revision: String,
    pub from_status: Option<String>,
    pub to_status: Option<String>,
    pub changes: Value,
}

impl From<&AuditRecord> for AuditEntry {
    fn from(record: &AuditRecord) -> Self {
        Self {
            id: record.id.to_string(),
            request_id: record.request_id.to_string(),
            actor: Actor {
                id: record.actor_id.to_string(),
                name: record.actor_name.clone(),
            },
            operation: record.operation.clone(),
            occurred_at: rfc3339(record.occurred_at),
            revision: record.revision.to_string(),
            from_status: record.from_status.clone(),
            to_status: record.to_status.clone(),
            changes: record.changes.clone(),
        }
    }
}

/// The kind of one-time operation feedback.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FeedbackKind {
    Success,
    Conflict,
    Error,
}

/// One-time operation feedback.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Feedback {
    pub kind: FeedbackKind,
    pub message: String,
    pub reload_url: Option<String>,
}
