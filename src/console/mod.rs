// mod.rs: Application console commands and scheduled tasks.
//
// Description:
// Defines the reference: operational commands for account provisioning,
// notification and attachment recovery, notification inspection and
// retry, demo delivery inspection, and readiness. Each command exits 0 when
// its operation succeeds, including cases in which no records are eligible for
// processing, and nonzero on invalid input, an invalid mode, or an operational
// failure. The scheduler runs reminder creation, notification recovery, and
// attachment cleanup once per minute.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use std::io::{BufRead, IsTerminal};
use std::time::Instant;

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};
use tracing::Instrument;

use crate::config::{Mode, settings};
use crate::mail::captured_messages;
use crate::services::{accounts, attachments, notifications, readiness};

/// Provision the fixed demo identities. Only available in demo mode.
#[command("reference:seed-demo")]
pub async fn seed_demo(console: &mut Console) -> laravel::Result<()> {
    let settings = settings()?;
    let report = accounts::seed_demo(settings.mode).await?;
    console.success(format!(
        "Demo accounts ready: {} created, {} verified.",
        report.created, report.verified
    ));
    Ok(())
}

/// Provision one deployment account. The password is read from standard
/// input without echo.
#[command("reference:create-user")]
pub async fn create_user(
    /// The account's email address.
    #[arg(long)]
    email: String,
    /// The account's display name.
    #[arg(long)]
    name: String,
    /// The account's role: REQUESTER, APPROVER, or ADMINISTRATOR.
    #[arg(long)]
    role: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let settings = settings()?;
    if settings.mode == Mode::Demo {
        console.error("reference:create-user is only available in deployment mode.");
        return Ok(2);
    }

    let password = if std::io::stdin().is_terminal() {
        console.password("Password").required(true).await?
    } else {
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
        line.trim_end_matches(['\r', '\n']).to_owned()
    };

    let account = match accounts::validate_new_account(&email, &name, &role, &password) {
        Ok(account) => account,
        Err(problems) => {
            for problem in problems {
                console.error(problem);
            }
            return Ok(2);
        }
    };

    let id = accounts::create_user(settings.mode, &account, &password).await?;
    console.success(format!(
        "Created account {id} with role {}.",
        account.role.as_str()
    ));
    Ok(0)
}

/// Create reminder intents that are eligible and do not yet exist.
#[command("reference:reminders")]
pub async fn reminders(console: &mut Console) -> laravel::Result<()> {
    let report = run_reminders().await?;
    console.success(format!(
        "Reminders: {} requests scanned, {} intents created.",
        report.requests, report.created
    ));
    Ok(())
}

/// Recover expired notification claims and dispatch due intents.
#[command("reference:recover-notifications")]
pub async fn recover_notifications(console: &mut Console) -> laravel::Result<u8> {
    let report = notifications::recover_and_dispatch().await?;
    console.success(format!(
        "Notifications: {} expired claims recovered ({} retried, {} failed), {} reserved, {} dispatched, \
         {} dispatch failures.",
        report.expired_claims, report.retried, report.failed, report.reserved, report.dispatched, report.dispatch_failures
    ));
    Ok(u8::from(report.dispatch_failures > 0))
}

/// Recover staging and pending-deletion attachment objects.
#[command("reference:cleanup-attachments")]
pub async fn cleanup_attachments(console: &mut Console) -> laravel::Result<u8> {
    let report = attachments::cleanup().await?;
    console.success(format!(
        "Attachments: {} removed, {} deferred with STORAGE_UNAVAILABLE, {} skipped.",
        report.removed, report.deferred, report.skipped
    ));
    Ok(u8::from(report.deferred > 0))
}

/// Inspect the durable notification intents.
#[command("reference:notification-status")]
pub async fn notification_status(
    /// Only list intents in this state.
    #[arg(long)]
    status: Option<String>,
    /// The number of intents to list, newest first.
    #[arg(long, default_value_t = 50)]
    limit: i64,
    console: &mut Console,
) -> laravel::Result<u8> {
    let valid = ["PENDING", "PROCESSING", "SENT", "FAILED", "CANCELLED"];
    if status
        .as_deref()
        .is_some_and(|status| !valid.contains(&status))
        || !(1..=1000).contains(&limit)
    {
        console.error("The status must be a valid notification intent state, and the limit must be between 1 and 1000.");
        return Ok(2);
    }

    let intents = notifications::statuses(status.as_deref(), limit).await?;
    let rows: Vec<[String; 8]> = intents
        .iter()
        .map(|intent| {
            [
                intent.id.to_string(),
                intent.request_id.to_string(),
                intent.kind.clone(),
                intent.recipient_id.to_string(),
                intent.status.clone(),
                intent.attempt_count.to_string(),
                intent
                    .next_attempt_at
                    .map(crate::services::rfc3339)
                    .unwrap_or_default(),
                intent.last_error_code.clone().unwrap_or_default(),
            ]
        })
        .collect();
    console.table(
        [
            "Intent",
            "Request",
            "Kind",
            "Recipient",
            "State",
            "Attempts",
            "Next attempt",
            "Last error",
        ],
        rows,
    );
    Ok(0)
}

/// Requeue one failed notification intent.
#[command("reference:retry-notification")]
pub async fn retry_notification(
    /// The ID of the failed intent.
    id: i64,
    console: &mut Console,
) -> laravel::Result<u8> {
    match notifications::retry_failed(id).await {
        Ok(outcome) => {
            tracing::info!(operation = "retry-notification", intent.id = id, result = ?outcome, "Operator recovery");
            console.success(format!("Intent {id}: {outcome:?}."));
            Ok(0)
        }
        Err(error) => match error.downcast_ref::<notifications::RetryRefused>() {
            Some(refused) => {
                console.error(format!("Intent {id} was not requeued: {refused}."));
                Ok(2)
            }
            None => Err(error),
        },
    }
}

/// List or inspect captured demo messages. Only available in demo mode.
#[command("reference:demo-deliveries")]
pub async fn demo_deliveries(
    /// Show the full message of this intent.
    #[arg(long)]
    intent: Option<i64>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let settings = settings()?;
    let Some(root) = settings
        .mail_capture_root
        .filter(|_| settings.mode == Mode::Demo)
    else {
        console.error("reference:demo-deliveries is only available in demo mode.");
        return Ok(2);
    };
    let messages = captured_messages(&root)?;

    if let Some(intent) = intent {
        let Some(message) = messages.iter().find(|message| message.intent_id == intent) else {
            console.error(format!(
                "No captured message was found for notification intent {intent}."
            ));
            return Ok(1);
        };
        console.line(serde_json::to_string_pretty(message)?);
        return Ok(0);
    }

    let rows: Vec<[String; 5]> = messages
        .iter()
        .map(|message| {
            [
                message.intent_id.to_string(),
                message.captured_at.clone(),
                message.to.join(", "),
                message.subject.clone(),
                message.message_id.clone(),
            ]
        })
        .collect();
    console.table(["Intent", "Captured", "To", "Subject", "Message ID"], rows);
    Ok(0)
}

/// Validate mode, configuration, migrations, accounts, database, and storage.
#[command("reference:check")]
pub async fn check(console: &mut Console) -> laravel::Result<()> {
    let settings = readiness::check_all().await?;
    console.success(format!(
        "The {} configuration is ready.",
        settings.mode.as_str()
    ));
    Ok(())
}

async fn run_reminders() -> laravel::Result<notifications::ReminderReport> {
    let settings = settings()?;
    notifications::create_reminders(settings.reminder_after_seconds).await
}

/// One scheduled task invocation and its completion event. When the
/// invocation is dropped before it records an outcome, the event reports an
/// interrupted invocation. It only writes a log event.
struct Invocation {
    correlation_id: String,
    operation: &'static str,
    started: Instant,
    recorded: bool,
}

impl Invocation {
    fn start(operation: &'static str) -> Self {
        Self {
            correlation_id: laravel::str::uuid().to_string(),
            operation,
            started: Instant::now(),
            recorded: false,
        }
    }

    fn span(&self) -> tracing::Span {
        tracing::info_span!(
            "scheduled_invocation",
            correlation_id = %self.correlation_id
        )
    }

    /// Mark the outcome as recorded and return the elapsed milliseconds.
    fn finish(&mut self) -> u64 {
        self.recorded = true;
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn fail(&mut self, outcome: &'static str, category: &'static str) {
        let duration_ms = self.finish();
        tracing::info!(
            correlation_id = %self.correlation_id,
            operation = self.operation,
            task = self.operation,
            duration_ms,
            result = outcome,
            error.category = category,
            "Scheduled task completed."
        );
    }
}

impl Drop for Invocation {
    fn drop(&mut self) {
        if !self.recorded {
            self.fail("interrupted", "INTERRUPTED");
        }
    }
}

/// The result and safe category of a scan that may partly fail.
const fn partial(failed: bool, category: &'static str) -> (&'static str, Option<&'static str>) {
    if failed {
        ("partial_failure", Some(category))
    } else {
        ("completed", None)
    }
}

async fn scheduled_reminders() -> laravel::Result<()> {
    let mut invocation = Invocation::start("reference:reminders");
    let report = match run_reminders().instrument(invocation.span()).await {
        Ok(report) => report,
        Err(error) => {
            invocation.fail("error", "SCHEDULED_OPERATION_FAILED");
            return Err(error);
        }
    };
    let duration_ms = invocation.finish();
    tracing::info!(
        correlation_id = %invocation.correlation_id,
        operation = invocation.operation,
        task = invocation.operation,
        duration_ms,
        result = "completed",
        requests = report.requests,
        created = report.created,
        "Scheduled task completed."
    );
    Ok(())
}

async fn scheduled_recovery() -> laravel::Result<()> {
    let mut invocation = Invocation::start("reference:recover-notifications");
    let report = match notifications::recover_and_dispatch()
        .instrument(invocation.span())
        .await
    {
        Ok(report) => report,
        Err(error) => {
            invocation.fail("error", "SCHEDULED_OPERATION_FAILED");
            return Err(error);
        }
    };
    let duration_ms = invocation.finish();
    let (outcome, category) = partial(report.dispatch_failures > 0, "DISPATCH_FAILED");
    tracing::info!(
        correlation_id = %invocation.correlation_id,
        operation = invocation.operation,
        task = invocation.operation,
        duration_ms,
        result = outcome,
        error.category = category,
        expired = report.expired_claims,
        reserved = report.reserved,
        dispatched = report.dispatched,
        dispatch_failures = report.dispatch_failures,
        "Scheduled task completed."
    );
    Ok(())
}

async fn scheduled_cleanup() -> laravel::Result<()> {
    let mut invocation = Invocation::start("reference:cleanup-attachments");
    let report = match attachments::cleanup().instrument(invocation.span()).await {
        Ok(report) => report,
        Err(error) => {
            invocation.fail("error", "SCHEDULED_OPERATION_FAILED");
            return Err(error);
        }
    };
    let duration_ms = invocation.finish();
    let (outcome, category) = partial(report.deferred > 0, "STORAGE_UNAVAILABLE");
    tracing::info!(
        correlation_id = %invocation.correlation_id,
        operation = invocation.operation,
        task = invocation.operation,
        duration_ms,
        result = outcome,
        error.category = category,
        removed = report.removed,
        deferred = report.deferred,
        skipped = report.skipped,
        "Scheduled task completed."
    );
    Ok(())
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule
        .call(scheduled_reminders)
        .name("reference:reminders")
        .every_minute();
    schedule
        .call(scheduled_recovery)
        .name("reference:recover-notifications")
        .every_minute();
    schedule
        .call(scheduled_cleanup)
        .name("reference:cleanup-attachments")
        .every_minute();
}
