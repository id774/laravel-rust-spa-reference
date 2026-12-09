// mod.rs: Transactional business operations.
//
// Description:
// Declares the request, attachment, audit, notification, account, and
// readiness operations. HTTP handlers, console commands, and queue jobs call
// these operations in process. A refused operation returns a Refused error,
// which the caller converts to the specified response.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

pub mod accounts;
pub mod attachments;
pub mod audit;
pub mod notifications;
pub mod readiness;
pub mod requests;

use std::fmt;

use laravel::db::Transaction;
use laravel::time::Timestamp;

/// The reason a business operation was rejected. A refusal rolls back every
/// write of the operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The record does not exist or the caller is not authorized to read it.
    NotFound,
    /// The caller can read the record but may not perform the action.
    Forbidden,
    /// The revision is stale or the current state doesn't allow the action.
    Conflict,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "the record was not found",
            Self::Forbidden => "the action is not permitted",
            Self::Conflict => "the record changed or no longer allows the action",
        })
    }
}

impl std::error::Error for Refused {}

impl Refused {
    /// The refusal that an error carries, if any.
    #[must_use]
    pub fn of(error: &laravel::Error) -> Option<Self> {
        error.downcast_ref::<Self>().copied()
    }
}

/// A private storage failure that results in an HTTP 503 response.
#[derive(Debug)]
pub struct StorageUnavailable(pub String);

impl fmt::Display for StorageUnavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "private storage is unavailable: {}", self.0)
    }
}

impl std::error::Error for StorageUnavailable {}

/// The database time of the current statement, read after the operation has
/// acquired its locks.
pub(crate) async fn operation_time(tx: &mut Transaction<'_>) -> laravel::Result<Timestamp> {
    laravel::db::query!(tx, "SELECT clock_timestamp()")
        .scalar::<Timestamp>()
        .await?
        .ok_or_else(|| laravel::Error::msg("the database returned no time"))
}

/// Format a timestamp as a UTC RFC 3339 string.
#[must_use]
pub fn rfc3339(time: Timestamp) -> String {
    time.to_string()
}
