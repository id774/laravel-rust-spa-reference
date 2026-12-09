// attachments.rs: Private attachment validation, storage, and recovery.
//
// Description:
// Validates uploaded files by name, size, extension, and file signature, and
// stores them on the private disk under a path derived only from a random
// UUID. An upload commits a staging registry row before writing, holds that
// row's lock while writing, and publishes the attachment with its request
// revision and audit record in one transaction. Removal and cleanup keep the
// registry and the private files recoverable without claiming atomicity
// between PostgreSQL and the filesystem.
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
use laravel::storage::{self, ByteStream, Disk};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::json;

use super::requests::{self, Actor, Permission, expect_one};
use super::{Refused, StorageUnavailable, audit, operation_time};
use crate::app::PRIVATE_DISK;
use crate::models::Status;

/// The largest accepted file, in bytes.
pub const MAX_FILE_BYTES: usize = 10 * 1024 * 1024;

/// The largest accepted multipart upload body, in bytes.
pub const MAX_UPLOAD_BODY_BYTES: usize = 12 * 1024 * 1024;

/// The longest accepted display filename, in Unicode scalar values.
pub const MAX_NAME_CHARS: usize = 255;

/// The maximum number of registry rows processed during one cleanup scan.
pub const CLEANUP_BATCH: i64 = 100;

/// A supported attachment format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaType {
    Pdf,
    Png,
    Jpeg,
}

impl MediaType {
    /// The stored media type.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pdf => "application/pdf",
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }

    fn from_extension(name: &str) -> Option<Self> {
        let (_, extension) = name.rsplit_once('.')?;
        match extension.to_ascii_lowercase().as_str() {
            "pdf" => Some(Self::Pdf),
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            _ => None,
        }
    }

    fn matches_signature(self, bytes: &[u8]) -> bool {
        match self {
            Self::Pdf => bytes.starts_with(b"%PDF-"),
            Self::Png => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            Self::Jpeg => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        }
    }
}

/// An uploaded file that passed validation.
#[derive(Clone, Debug)]
pub struct ValidFile {
    pub name: String,
    pub media_type: MediaType,
    pub bytes: Vec<u8>,
}

/// Validate a display filename.
///
/// # Errors
///
/// Returns a safe message for an empty, reserved, overlong, or unsafe name.
pub fn validate_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("The file must have a name.");
    }
    if name == "." || name == ".." {
        return Err("The file name is not allowed.");
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err("The file name must not be longer than 255 characters.");
    }
    if name
        .chars()
        .any(|character| character.is_control() || character == '/' || character == '\\')
    {
        return Err("The file name must not contain control characters or path separators.");
    }
    Ok(())
}

/// Validate an uploaded file's name, size, extension, and signature.
///
/// # Errors
///
/// Returns a safe message that describes the first failed check.
pub fn validate_file(name: &str, bytes: Vec<u8>) -> Result<ValidFile, &'static str> {
    validate_name(name)?;
    if bytes.is_empty() {
        return Err("The file must not be empty.");
    }
    if bytes.len() > MAX_FILE_BYTES {
        return Err("The file must not be larger than 10 MiB.");
    }
    let Some(media_type) = MediaType::from_extension(name) else {
        return Err("The file must be a PDF, PNG, or JPEG file.");
    };
    if !media_type.matches_signature(&bytes) {
        return Err("The file content does not match its PDF, PNG, or JPEG extension.");
    }
    Ok(ValidFile {
        name: name.to_owned(),
        media_type,
        bytes,
    })
}

/// The private storage path of an object.
#[must_use]
pub fn object_path(key: Uuid) -> String {
    format!("attachments/{}", key.hyphenated())
}

fn private_disk() -> laravel::Result<Disk> {
    storage::disk(PRIVATE_DISK).map_err(|error| StorageUnavailable(error.to_string()).into())
}

/// Check, without holding a lock, that the caller may add or remove an
/// attachment at this revision. The same checks are repeated within the
/// transaction.
///
/// # Errors
///
/// Fails with a [`Refused`] error under the same rules as the final check.
pub async fn precheck(actor: Actor, request_id: i64, revision: i64) -> laravel::Result<()> {
    db::transaction(async |tx| {
        requests::lock_and_check(
            tx,
            actor,
            request_id,
            Permission::Owner,
            revision,
            Status::Draft,
        )
        .await?;
        Ok(())
    })
    .await
}

/// Store an uploaded file and attach it to the caller's draft. Returns the
/// new attachment ID.
///
/// # Errors
///
/// Fails with a [`Refused`] error when the final checks fail, with
/// [`StorageUnavailable`] when the file can't be written, or with a database
/// error. Any failure leaves the staging object for cleanup.
pub async fn upload(
    actor: Actor,
    request_id: i64,
    revision: i64,
    file: ValidFile,
) -> laravel::Result<i64> {
    let disk = private_disk()?;
    let key = laravel::str::uuid();

    db::transaction(async |tx| {
        db::query!(
            tx,
            "INSERT INTO file_objects (storage_key, state, created_at, cleanup_after)
             VALUES ({key}, 'STAGING', clock_timestamp(), clock_timestamp() + interval '1 hour')"
        )
        .insert()
        .await?;
        Ok(())
    })
    .await?;

    let ValidFile {
        name,
        media_type,
        bytes,
    } = file;
    let size = bytes.len() as i64;
    let path = object_path(key);

    db::transaction(async |tx| {
        let state = db::query!(tx, "SELECT state FROM file_objects WHERE storage_key = {key} FOR UPDATE")
            .scalar::<String>()
            .await?;
        if state.as_deref() != Some("STAGING") {
            return Err(laravel::Error::msg("the staging object is no longer available"));
        }

        match disk.exists(&path).await {
            Ok(false) => {}
            Ok(true) => return Err(StorageUnavailable("the storage key is already in use".to_owned()).into()),
            Err(error) => return Err(StorageUnavailable(error.to_string()).into()),
        }
        disk.put(&path, bytes)
            .await
            .map_err(|error| laravel::Error::from(StorageUnavailable(error.to_string())))?;

        let locked = requests::lock_and_check(tx, actor, request_id, Permission::Owner, revision, Status::Draft).await?;
        let now = operation_time(tx).await?;
        let next = locked.revision + 1;
        let media = media_type.as_str();

        let attachment_id = db::query!(
            tx,
            "INSERT INTO attachments (request_id, storage_key, original_name, media_type, size_bytes, created_at)
             VALUES ({request_id}, {key}, {name}, {media}, {size}, {now})
             RETURNING id"
        )
        .insert_returning_id()
        .await?
        .ok_or_else(|| laravel::Error::msg("the new attachment has no ID"))?;

        db::query!(
            tx,
            "UPDATE file_objects SET state = 'LIVE', cleanup_after = NULL WHERE storage_key = {key}"
        )
        .update()
        .await?;

        let changed = db::query!(
            tx,
            "UPDATE requests SET revision = {next}, updated_at = {now}
             WHERE id = {request_id} AND revision = {revision}"
        )
        .update()
        .await?;
        expect_one(changed)?;

        audit::record(
            tx,
            audit::Entry {
                request_id,
                actor_id: actor.id,
                operation: audit::Operation::AttachmentAdded,
                occurred_at: now,
                revision: next,
                from_status: Some(Status::Draft),
                to_status: Some(Status::Draft),
                changes: json!({
                    "attachmentId": attachment_id.to_string(),
                    "name": name,
                    "mediaType": media,
                    "size": size,
                }),
            },
        )
        .await?;

        Ok(attachment_id)
    })
    .await
}

/// Attachment information displayed on a request detail page.
#[derive(Clone, Debug, db::FromRow)]
pub struct AttachmentRecord {
    pub id: i64,
    pub request_id: i64,
    pub original_name: String,
    pub media_type: String,
    pub size_bytes: i64,
    pub created_at: Timestamp,
}

/// List a request's attachments in creation order. The caller has already
/// authorized the request.
///
/// # Errors
///
/// Fails when the database can't be read.
pub async fn list(request_id: i64) -> laravel::Result<Vec<AttachmentRecord>> {
    db::query!(
        "SELECT id, request_id, original_name, media_type, size_bytes, created_at
         FROM attachments WHERE request_id = {request_id}
         ORDER BY created_at ASC, id ASC"
    )
    .select_as::<AttachmentRecord>()
    .await
}

/// An opened attachment, ready to stream.
pub struct Download {
    pub name: String,
    pub size: u64,
    pub stream: ByteStream,
}

impl std::fmt::Debug for Download {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Download")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, db::FromRow)]
struct StoredAttachment {
    storage_key: Uuid,
    original_name: String,
    size_bytes: i64,
}

/// Authorize and open an attachment of a readable request.
///
/// # Errors
///
/// Fails with [`Refused::NotFound`] when the request or the association is
/// not readable, and with [`StorageUnavailable`] when the object is missing
/// or unreadable.
pub async fn open(actor: Actor, request_id: i64, attachment_id: i64) -> laravel::Result<Download> {
    let disk = private_disk()?;

    db::transaction(async |tx| {
        let row = db::query!(
            tx,
            "SELECT owner_id, status FROM requests WHERE id = {request_id} FOR SHARE"
        )
        .select_one_as::<(i64, Status)>()
        .await?;
        let Some((owner_id, status)) = row else {
            return Err(Refused::NotFound.into());
        };
        if !current_readable(tx, actor, owner_id, status).await? {
            return Err(Refused::NotFound.into());
        }

        let stored: Option<StoredAttachment> = db::query!(
            tx,
            "SELECT storage_key, original_name, size_bytes FROM attachments
             WHERE id = {attachment_id} AND request_id = {request_id}"
        )
        .select_one_as()
        .await?;
        let Some(stored) = stored else {
            return Err(Refused::NotFound.into());
        };

        let file = disk
            .read_stream(&object_path(stored.storage_key))
            .await
            .map_err(|error| laravel::Error::from(StorageUnavailable(error.to_string())))?;
        let expected = u64::try_from(stored.size_bytes).unwrap_or_default();
        if file.metadata.size != expected {
            return Err(
                StorageUnavailable("the stored object has an unexpected size".to_owned()).into(),
            );
        }

        Ok(Download {
            name: stored.original_name,
            size: expected,
            stream: file.stream,
        })
    })
    .await
}

async fn current_readable(
    tx: &mut Transaction<'_>,
    actor: Actor,
    owner_id: i64,
    status: Status,
) -> laravel::Result<bool> {
    let actor_id = actor.id;
    let role = db::query!(tx, "SELECT role FROM users WHERE id = {actor_id}")
        .scalar::<crate::models::Role>()
        .await?;
    Ok(role.is_some_and(|role| role == actor.role && requests::readable(actor, owner_id, status)))
}

/// Whether an attachment of a readable request exists.
///
/// # Errors
///
/// Fails when the database can't be read.
pub async fn exists(request_id: i64, attachment_id: i64) -> laravel::Result<bool> {
    Ok(db::query!(
        "SELECT 1 FROM attachments WHERE id = {attachment_id} AND request_id = {request_id}"
    )
    .select_one()
    .await?
    .is_some())
}

#[derive(Clone, Debug, db::FromRow)]
struct RemovedAttachment {
    storage_key: Uuid,
    original_name: String,
    media_type: String,
    size_bytes: i64,
}

/// Remove an attachment from the caller's draft. The physical file is
/// deleted after commit, or later by cleanup.
///
/// # Errors
///
/// Fails with a [`Refused`] error when the request or attachment is not
/// available to the caller, the revision is stale, or the request is no
/// longer a draft.
pub async fn remove(
    actor: Actor,
    request_id: i64,
    attachment_id: i64,
    revision: i64,
) -> laravel::Result<()> {
    let key = db::transaction(async |tx| {
        let locked = requests::lock_and_check(tx, actor, request_id, Permission::Owner, revision, Status::Draft).await?;

        let removed: Option<RemovedAttachment> = db::query!(
            tx,
            "SELECT a.storage_key, a.original_name, a.media_type, a.size_bytes
             FROM attachments a
             JOIN file_objects f ON f.storage_key = a.storage_key AND f.state = 'LIVE'
             WHERE a.id = {attachment_id} AND a.request_id = {request_id}
             FOR UPDATE OF a, f"
        )
        .select_one_as()
        .await?;
        let Some(removed) = removed else {
            return Err(Refused::NotFound.into());
        };

        let now = operation_time(tx).await?;
        let next = locked.revision + 1;
        let key = removed.storage_key;

        db::query!(tx, "DELETE FROM attachments WHERE id = {attachment_id}")
            .update()
            .await?;
        db::query!(
            tx,
            "UPDATE file_objects SET state = 'DELETE_PENDING', cleanup_after = {now} WHERE storage_key = {key}"
        )
        .update()
        .await?;
        let changed = db::query!(
            tx,
            "UPDATE requests SET revision = {next}, updated_at = {now}
             WHERE id = {request_id} AND revision = {revision}"
        )
        .update()
        .await?;
        expect_one(changed)?;

        audit::record(
            tx,
            audit::Entry {
                request_id,
                actor_id: actor.id,
                operation: audit::Operation::AttachmentRemoved,
                occurred_at: now,
                revision: next,
                from_status: Some(Status::Draft),
                to_status: Some(Status::Draft),
                changes: json!({
                    "attachmentId": attachment_id.to_string(),
                    "name": removed.original_name,
                    "mediaType": removed.media_type,
                    "size": removed.size_bytes,
                }),
            },
        )
        .await?;

        Ok(key)
    })
    .await?;

    if let Err(error) = reclaim(key).await {
        tracing::warn!(error.category = "CLEANUP_DEFERRED", %error, "Deferred physical deletion to cleanup");
    }
    Ok(())
}

/// The counts that a cleanup scan reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CleanupReport {
    pub removed: u64,
    pub deferred: u64,
    pub skipped: u64,
}

/// The outcome of processing one registry row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reclaimed {
    Removed,
    Deferred,
    Skipped,
}

/// Remove due staging and pending-deletion objects.
///
/// # Errors
///
/// Fails when the database can't be read. A failed physical deletion is
/// counted and retried later instead.
pub async fn cleanup() -> laravel::Result<CleanupReport> {
    let mut report = CleanupReport::default();

    let due = db::query!(
        "SELECT storage_key FROM file_objects
         WHERE state IN ('STAGING', 'DELETE_PENDING') AND cleanup_after <= clock_timestamp()
         ORDER BY cleanup_after, storage_key
         LIMIT {CLEANUP_BATCH}"
    )
    .select_as::<Uuid>()
    .await?;

    for key in due {
        match reclaim(key).await? {
            Reclaimed::Removed => report.removed += 1,
            Reclaimed::Deferred => report.deferred += 1,
            Reclaimed::Skipped => report.skipped += 1,
        }
    }

    Ok(report)
}

/// Delete one due unreferenced object and its registry row.
async fn reclaim(key: Uuid) -> laravel::Result<Reclaimed> {
    let disk = private_disk();

    db::transaction(async |tx| {
        let due = db::query!(
            tx,
            "SELECT 1 FROM file_objects f
             WHERE f.storage_key = {key}
               AND f.state IN ('STAGING', 'DELETE_PENDING')
               AND f.cleanup_after <= clock_timestamp()
               AND NOT EXISTS (SELECT 1 FROM attachments a WHERE a.storage_key = f.storage_key)
             FOR UPDATE SKIP LOCKED"
        )
        .select_one()
        .await?;
        if due.is_none() {
            return Ok(Reclaimed::Skipped);
        }

        let deleted = match &disk {
            Ok(disk) => disk.delete(&object_path(key)).await.map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        if let Err(error) = deleted {
            db::query!(
                tx,
                "UPDATE file_objects SET cleanup_after = clock_timestamp() + interval '5 minutes'
                 WHERE storage_key = {key}"
            )
            .update()
            .await?;
            tracing::warn!(error.category = "STORAGE_UNAVAILABLE", %error, "Could not delete a private object");
            return Ok(Reclaimed::Deferred);
        }

        db::query!(tx, "DELETE FROM file_objects WHERE storage_key = {key}")
            .update()
            .await?;
        Ok(Reclaimed::Removed)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_supported_signatures_and_extensions() {
        let pdf = validate_file("Report.PDF", b"%PDF-1.7\n".to_vec()).unwrap();
        assert_eq!(pdf.media_type, MediaType::Pdf);
        let png = validate_file("a.png", b"\x89PNG\r\n\x1a\nrest".to_vec()).unwrap();
        assert_eq!(png.media_type, MediaType::Png);
        let jpeg = validate_file("b.JPeG", vec![0xFF, 0xD8, 0xFF, 0xE0]).unwrap();
        assert_eq!(jpeg.media_type, MediaType::Jpeg);
    }

    #[test]
    fn rejects_inconsistent_or_unsafe_files() {
        assert!(validate_file("a.png", b"%PDF-1.7".to_vec()).is_err());
        assert!(validate_file("a.gif", b"GIF89a".to_vec()).is_err());
        assert!(validate_file("noextension", b"%PDF-".to_vec()).is_err());
        assert!(validate_file("a.pdf", Vec::new()).is_err());
        assert!(validate_file("a.pdf", vec![b'%'; MAX_FILE_BYTES + 1]).is_err());
        for name in ["", ".", "..", "a/b.pdf", "a\\b.pdf", "a\0.pdf", "a\n.pdf"] {
            assert!(validate_file(name, b"%PDF-".to_vec()).is_err(), "{name:?}");
        }
        assert!(validate_name(&"a".repeat(256)).is_err());
        assert!(validate_name(&"é".repeat(255)).is_ok());
    }
}
