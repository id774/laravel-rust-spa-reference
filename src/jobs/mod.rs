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

use std::time::Instant;

use laravel::mail;
use laravel::queue::{Queueable, job};
use tracing::Instrument;

use crate::config::Mode;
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
        let mut completion = Completion::start(self.intent_id);
        let span = tracing::info_span!(
            "notification",
            correlation_id = %completion.correlation_id
        );
        let result = run(self.intent_id, &mut completion.observed)
            .instrument(span)
            .await;
        completion.record(&result);
        result.map(|_| ())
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
    run(intent_id, &mut Observed::default()).await
}

/// What one delivery attempt revealed for its completion event.
#[derive(Clone, Copy, Debug, Default)]
struct Observed {
    attempt: Option<i32>,
    category: Option<FailureCategory>,
}

async fn run(intent_id: i64, observed: &mut Observed) -> laravel::Result<DeliveryResult> {
    let smtp = crate::config::settings()?.mode == Mode::Deployment;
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
    observed.attempt = Some(claim.attempt);

    // A recipient that SMTP can never accept is not sent, so that it does not
    // enter the recoverable retry cycle.
    let delivery = if smtp && claim.recipient_email.parse::<lettre::Address>().is_err() {
        Delivery::Permanent(FailureCategory::SmtpPermanent)
    } else {
        let notification = Notification::new(
            claim.intent_id,
            claim.kind,
            claim.request_id,
            &claim.payload,
        );
        let sent = mail::to(claim.recipient_email.as_str())
            .send(notification)
            .await;
        match sent {
            Ok(_) => Delivery::Accepted,
            Err(error) => delivery_failure(&error).map_or(
                Delivery::Recoverable(FailureCategory::TransportUnavailable),
                DeliveryFailure::delivery,
            ),
        }
    };
    observed.category = match delivery {
        Delivery::Accepted => None,
        Delivery::Recoverable(category) | Delivery::Permanent(category) => Some(category),
    };

    let finalized = notifications::finalize(&claim, delivery).await?;
    Ok(DeliveryResult::Finalized(finalized))
}

/// The classified delivery failure of an error, even when the framework
/// wrapped it.
fn delivery_failure(error: &laravel::Error) -> Option<DeliveryFailure> {
    error
        .downcast_ref::<DeliveryFailure>()
        .copied()
        .or_else(|| {
            error
                .chain()
                .find_map(|source| source.downcast_ref::<DeliveryFailure>().copied())
        })
}

/// The completion event of one job execution. When the execution is dropped
/// before it records an outcome, such as after a timeout, the event reports
/// an interrupted execution. It only writes a log event.
struct Completion {
    correlation_id: String,
    intent_id: i64,
    started: Instant,
    observed: Observed,
    recorded: bool,
}

impl Completion {
    fn start(intent_id: i64) -> Self {
        Self {
            correlation_id: laravel::str::uuid().to_string(),
            intent_id,
            started: Instant::now(),
            observed: Observed::default(),
            recorded: false,
        }
    }

    fn record(&mut self, result: &laravel::Result<DeliveryResult>) {
        let category = self.observed.category.map(FailureCategory::as_str);
        let (outcome, category) = match result {
            Ok(DeliveryResult::Skipped) => ("skipped", None),
            Ok(DeliveryResult::Cancelled) => ("cancelled", None),
            Ok(DeliveryResult::Finalized(Finalized::Sent)) => ("sent", None),
            Ok(DeliveryResult::Finalized(Finalized::Retrying)) => ("retrying", category),
            Ok(DeliveryResult::Finalized(Finalized::Failed)) => ("failed", category),
            Ok(DeliveryResult::Finalized(Finalized::Stale)) => ("stale", Some("STALE_CLAIM")),
            Err(_) => ("error", Some("NOTIFICATION_OPERATION_FAILED")),
        };
        self.emit(outcome, category);
    }

    fn emit(&mut self, outcome: &'static str, category: Option<&str>) {
        self.recorded = true;
        let attempt = self.observed.attempt;
        let duration_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        tracing::info!(
            correlation_id = %self.correlation_id,
            operation = "notification.deliver",
            intent.id = self.intent_id,
            attempt,
            result = outcome,
            duration_ms,
            error.category = category,
            "Notification job completed."
        );
    }
}

impl Drop for Completion {
    fn drop(&mut self) {
        if !self.recorded {
            self.emit("interrupted", Some("INTERRUPTED"));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fmt;
    use std::sync::{Arc, Mutex};

    use tracing::field::{Field, Visit};
    use tracing::span::{Attributes, Id, Record};
    use tracing::{Event, Metadata, Subscriber};

    use super::*;

    type Fields = Vec<(String, String)>;

    /// A subscriber that keeps the fields of every event.
    #[derive(Clone, Default)]
    struct Events(Arc<Mutex<Vec<Fields>>>);

    struct Collect(Fields);

    impl Visit for Collect {
        fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
            self.0.push((field.name().to_owned(), format!("{value:?}")));
        }

        fn record_str(&mut self, field: &Field, value: &str) {
            self.0.push((field.name().to_owned(), value.to_owned()));
        }
    }

    impl Subscriber for Events {
        fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
            true
        }

        fn new_span(&self, _span: &Attributes<'_>) -> Id {
            Id::from_u64(1)
        }

        fn record(&self, _span: &Id, _values: &Record<'_>) {}

        fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

        fn event(&self, event: &Event<'_>) {
            let mut fields = Collect(Vec::new());
            event.record(&mut fields);
            self.0.lock().unwrap().push(fields.0);
        }

        fn enter(&self, _span: &Id) {}

        fn exit(&self, _span: &Id) {}
    }

    fn field<'a>(event: &'a Fields, name: &str) -> Option<&'a str> {
        event
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn unfinished_delivery_completion_is_interrupted() {
        let events = Events::default();
        tracing::subscriber::with_default(events.clone(), || {
            // A completed execution records once and not again when dropped.
            let mut completed = Completion::start(7);
            completed.observed.attempt = Some(2);
            completed.record(&Ok(DeliveryResult::Finalized(Finalized::Sent)));
            drop(completed);
            assert_eq!(events.0.lock().unwrap().len(), 1);

            // An execution dropped before its outcome records one
            // interrupted event with the attempt it had claimed.
            let mut unfinished = Completion::start(8);
            unfinished.observed.attempt = Some(1);
            drop(unfinished);
        });

        let events = events.0.lock().unwrap();
        assert_eq!(events.len(), 2);
        let (completed, interrupted) = (&events[0], &events[1]);
        assert_eq!(
            field(completed, "message"),
            Some("Notification job completed.")
        );
        assert_eq!(field(completed, "result"), Some("sent"));
        assert_eq!(field(completed, "intent.id"), Some("7"));
        assert_eq!(field(completed, "attempt"), Some("2"));
        assert_eq!(field(completed, "error.category"), None);
        assert_eq!(field(interrupted, "result"), Some("interrupted"));
        assert_eq!(field(interrupted, "error.category"), Some("INTERRUPTED"));
        assert_eq!(field(interrupted, "intent.id"), Some("8"));
        assert_eq!(field(interrupted, "attempt"), Some("1"));
        for event in [completed, interrupted] {
            assert_eq!(field(event, "operation"), Some("notification.deliver"));
            assert!(field(event, "duration_ms").unwrap().parse::<u64>().is_ok());
        }
        assert_ne!(
            field(completed, "correlation_id"),
            field(interrupted, "correlation_id")
        );
    }
}
