// mod.rs: Notification mailable and mail transports.
//
// Description:
// Declares the notification mailable and the two custom mail transports:
// the local capture transport of the demo and the Lettre SMTP transport of
// deployment. Both receive the intent ID as a transport option, derive a
// stable message identifier from it, and report failures with a safe
// delivery category for the outbox.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

mod capture;
mod notification;
mod smtp;

pub use self::capture::{CaptureTransport, CapturedMessage, captured_messages};
pub use self::notification::{IntentId, Notification};
pub use self::smtp::SmtpTransport;

use std::fmt;

use laravel::mail::Email;

use crate::services::notifications::{Delivery, FailureCategory};

/// A failed delivery attempt with its safe category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeliveryFailure {
    pub category: FailureCategory,
    pub permanent: bool,
}

impl DeliveryFailure {
    /// A failure that a later attempt may overcome.
    #[must_use]
    pub const fn recoverable(category: FailureCategory) -> Self {
        Self {
            category,
            permanent: false,
        }
    }

    /// A failure that repeating the attempt can't overcome.
    #[must_use]
    pub const fn permanent(category: FailureCategory) -> Self {
        Self {
            category,
            permanent: true,
        }
    }

    /// The outcome that the outbox records.
    #[must_use]
    pub const fn delivery(self) -> Delivery {
        if self.permanent {
            Delivery::Permanent(self.category)
        } else {
            Delivery::Recoverable(self.category)
        }
    }
}

impl fmt::Display for DeliveryFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the notification delivery failed with {}",
            self.category.as_str()
        )
    }
}

impl std::error::Error for DeliveryFailure {}

/// The stable message identifier of an intent, using the sender's domain.
#[must_use]
pub fn message_id(email: &Email, intent_id: i64) -> String {
    let domain = email
        .from()
        .email()
        .rsplit_once('@')
        .map_or("localhost", |(_, domain)| domain);
    format!("<intent-{intent_id}@{domain}>")
}

/// The intent ID that a rendered notification carries.
///
/// # Errors
///
/// Fails permanently when the email isn't an intent notification.
pub fn intent_of(email: &Email) -> Result<i64, DeliveryFailure> {
    email
        .option::<IntentId>()
        .ok()
        .flatten()
        .map(|option| option.0)
        .ok_or(DeliveryFailure::permanent(
            FailureCategory::TransportUnavailable,
        ))
}
