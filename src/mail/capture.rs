// capture.rs: Local capture transport of the demo.
//
// Description:
// Stores each rendered notification as one JSON record per intent in the
// private capture directory, without using the network. A record is
// written to a hidden temporary file and published with a link that never
// replaces an existing record, so a repeated capture of the same intent
// succeeds without a second record and temporary writes are never listed.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use laravel::mail::{Email, SentMessage, Transport};
use serde::{Deserialize, Serialize};

use super::{DeliveryFailure, intent_of, message_id};
use crate::services::notifications::FailureCategory;

/// A captured demo message.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapturedMessage {
    pub intent_id: i64,
    pub message_id: String,
    pub subject: String,
    pub to: Vec<String>,
    pub text: Option<String>,
    pub html: Option<String>,
    pub captured_at: String,
}

/// The demo capture transport.
#[derive(Clone, Debug)]
pub struct CaptureTransport {
    root: PathBuf,
}

impl CaptureTransport {
    /// A transport that writes to a capture directory.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The transport of the validated demo configuration.
    ///
    /// # Errors
    ///
    /// Fails when the configuration is invalid or has no capture directory.
    pub fn from_settings() -> laravel::Result<Self> {
        let settings = crate::config::settings()?;
        let root = settings.mail_capture_root.ok_or_else(|| {
            laravel::Error::msg("the capture transport is only available in demo mode")
        })?;
        Ok(Self::new(root))
    }

    async fn publish(&self, intent_id: i64, record: &CapturedMessage) -> std::io::Result<()> {
        tokio::fs::create_dir_all(&self.root).await?;
        let target = self.root.join(format!("intent-{intent_id}.json"));
        if tokio::fs::try_exists(&target).await? {
            return Ok(());
        }

        let temporary = self.root.join(format!(
            ".capture-{}.tmp",
            laravel::str::uuid().hyphenated()
        ));
        let bytes = serde_json::to_vec_pretty(record).map_err(std::io::Error::other)?;
        tokio::fs::write(&temporary, bytes).await?;
        tokio::fs::File::open(&temporary).await?.sync_all().await?;

        let linked = tokio::fs::hard_link(&temporary, &target).await;
        let removed = tokio::fs::remove_file(&temporary).await;
        match linked {
            Ok(()) => removed,
            Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
            Err(error) => Err(error),
        }
    }
}

impl Transport for CaptureTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let intent_id = intent_of(email)?;
        let id = message_id(email, intent_id);
        let record = CapturedMessage {
            intent_id,
            message_id: id.clone(),
            subject: email.subject().to_owned(),
            to: email
                .to()
                .iter()
                .map(|address| address.email().to_owned())
                .collect(),
            text: email.text().map(str::to_owned),
            html: email.html().map(str::to_owned),
            captured_at: crate::services::rfc3339(laravel::time::Timestamp::now()),
        };

        self.publish(intent_id, &record).await.map_err(|error| {
            tracing::warn!(intent.id = intent_id, error.kind = ?error.kind(), "Could not capture a demo message");
            DeliveryFailure::recoverable(FailureCategory::TransportUnavailable)
        })?;

        Ok(SentMessage::new(id))
    }
}

/// Read the captured messages, ordered by intent ID.
///
/// # Errors
///
/// Fails when the capture directory can't be read.
pub fn captured_messages(root: &Path) -> std::io::Result<Vec<CapturedMessage>> {
    let mut messages = Vec::new();
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(messages),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !(name.starts_with("intent-") && name.ends_with(".json")) {
            continue;
        }
        let bytes = std::fs::read(entry.path())?;
        if let Ok(message) = serde_json::from_slice::<CapturedMessage>(&bytes) {
            messages.push(message);
        }
    }
    messages.sort_by_key(|message| message.intent_id);
    Ok(messages)
}
