// mod.rs: Queue jobs.
//
// Description:
// Declares the notification delivery job, which carries only the stable
// intent ID. The job performs one delivery attempt through the framework: it
// claims a due intent in a short transaction, sends the rendered notification
// outside any transaction, and finalizes the attempt with its claim token.
// Retries belong to the outbox policy, not to the queue.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::mail;
use laravel::queue::{Queueable, job};

use crate::mail::{DeliveryFailure, Notification};
use crate::services::notifications::{self, ClaimOutcome, Delivery, FailureCategory, Finalized};

/// Deliver one notification intent.
#[derive(Queueable)]
pub struct DeliverNotification {
    pub intent_id: i64,
}

#[job(tries = 1, timeout = 60.seconds())]
impl DeliverNotification {
    async fn handle(self) -> laravel::Result<()> {
        deliver(self.intent_id).await.map(|_| ())
    }
}

/// The outcome of a delivery job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeliveryResult {
    Skipped,
    Cancelled,
    Finalized(Finalized),
}

/// Claim, send, and finalize one intent.
///
/// # Errors
///
/// Fails when the claim or the finalization can't be written. An interrupted
/// delivery attempt is recovered after its claim expires.
pub async fn deliver(intent_id: i64) -> laravel::Result<DeliveryResult> {
    let claim = match notifications::claim(intent_id).await? {
        ClaimOutcome::Claimed(claim) => claim,
        ClaimOutcome::Cancelled => {
            tracing::info!(
                intent.id = intent_id,
                result = "cancelled",
                "Cancelled an ineligible reminder"
            );
            return Ok(DeliveryResult::Cancelled);
        }
        ClaimOutcome::Skipped => return Ok(DeliveryResult::Skipped),
    };

    let notification = Notification::new(
        claim.intent_id,
        claim.kind,
        claim.request_id,
        &claim.payload,
    );
    let sent = mail::to(claim.recipient_email.as_str())
        .send(notification)
        .await;
    let delivery = match sent {
        Ok(_) => Delivery::Accepted,
        Err(error) => match error.downcast_ref::<DeliveryFailure>() {
            Some(failure) => failure.delivery(),
            None => Delivery::Recoverable(FailureCategory::TransportUnavailable),
        },
    };

    let finalized = notifications::finalize(&claim, delivery).await?;
    let category = match delivery {
        Delivery::Accepted => None,
        Delivery::Recoverable(category) | Delivery::Permanent(category) => Some(category.as_str()),
    };
    tracing::info!(
        intent.id = intent_id,
        attempt = claim.attempt,
        result = ?finalized,
        error.category = category,
        "Finished a notification attempt"
    );
    Ok(DeliveryResult::Finalized(finalized))
}
