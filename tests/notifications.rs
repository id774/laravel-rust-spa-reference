// tests/notifications.rs: Durable notification delivery and scheduler tests.
//
// Description:
// Exercises the notification outbox with real PostgreSQL, the framework
// database queue and worker, the demo capture transport, and a controlled
// local SMTP endpoint with STARTTLS and implicit TLS: mail content,
// certificate verification, accepted, transient, and permanent outcomes,
// bounded retries and the transport timeout, explicit operator retry,
// expired and duplicate claims, uncertain completion, reminder creation and
// cancellation, the scheduler, and unchanged business state.
//
// Test:
// TEST_DATABASE_URL=postgres://... cargo test --locked --test notifications
//
// Requirements:
// Rust 1.99.0 with Cargo and a PostgreSQL 17 server on which the test
// account can create and remove databases. Build the frontend assets as
// described in doc/DEVELOPMENT.md section 6 before running the tests.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::process::Output;
use std::time::Duration;

use serde_json::{Value, json};
use support::smtp::{Behavior, SmtpServer, Tls};
use support::{
    HttpClient, Instance, Mode, PASSWORD, Process, create_request, eventually, mutate, provision,
    signed_in,
};

const REQUESTER: &str = "requester@reference.test";
const APPROVER: &str = "approver@reference.test";
const SECOND_APPROVER: &str = "second.approver@reference.test";
const DEMO_REQUESTER: &str = "requester@example.test";
const DEMO_APPROVER: &str = "approver@example.test";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Intent {
    id: i64,
    request_id: i64,
    kind: String,
    recipient: String,
    status: String,
    attempts: i32,
    error: Option<String>,
}

async fn intents(instance: &Instance) -> Vec<Intent> {
    instance
        .db
        .rows(
            "SELECT id, request_id, kind, recipient_email, status, attempt_count, last_error_code
             FROM notification_intents ORDER BY id",
        )
        .await
        .iter()
        .map(|row| Intent {
            id: row.get(0),
            request_id: row.get(1),
            kind: row.get(2),
            recipient: row.get(3),
            status: row.get(4),
            attempts: row.get(5),
            error: row.get(6),
        })
        .collect()
}

async fn intent(instance: &Instance, id: i64) -> Intent {
    intents(instance)
        .await
        .into_iter()
        .find(|intent| intent.id == id)
        .unwrap()
}

/// Minutes from the last update to the next attempt of a pending intent.
async fn retry_minutes(instance: &Instance, id: i64) -> i64 {
    instance
        .db
        .id(&format!(
            "SELECT round(extract(epoch FROM next_attempt_at - updated_at) / 60)::bigint
             FROM notification_intents WHERE id = {id} AND next_attempt_at = dispatch_after"
        ))
        .await
}

/// Make every pending intent due now, as if its retry time had arrived.
async fn make_due(instance: &Instance) {
    instance
        .db
        .execute(
            "UPDATE notification_intents
             SET next_attempt_at = now() - interval '1 second', dispatch_after = now() - interval '1 second'
             WHERE status = 'PENDING'",
        )
        .await;
}

/// Run the recovery command, then let a worker process the queued jobs.
async fn deliver(instance: &Instance) -> String {
    let output = instance.run_ok(&["reference:recover-notifications"]).await;
    instance.work_queue().await;
    output
}

/// The business state that notification processing must not change.
async fn business_state(instance: &Instance) -> (String, i64) {
    let requests = instance
        .db
        .text("SELECT coalesce(string_agg(id || ':' || status || ':' || revision, ',' ORDER BY id), '') FROM requests")
        .await
        .unwrap();
    let audits = instance
        .db
        .count("SELECT count(*) FROM audit_records")
        .await;
    (requests, audits)
}

/// Move a request's recorded times into the past, keeping their order.
async fn age(instance: &Instance, ids: &str, interval: &str) {
    instance
        .db
        .execute(&format!(
            "UPDATE requests SET created_at = created_at - interval '{interval}',
                 updated_at = updated_at - interval '{interval}',
                 submitted_at = submitted_at - interval '{interval}',
                 decided_at = decided_at - interval '{interval}'
             WHERE id IN ({ids})"
        ))
        .await;
}

async fn submit(client: &mut HttpClient, id: i64, revision: &str) {
    mutate(
        client,
        "POST",
        &format!("/requests/{id}/submit"),
        json!({ "revision": revision }),
    )
    .await
    .assert_status(303);
}

async fn submitted(client: &mut HttpClient, title: &str) -> i64 {
    let id = create_request(client, title, "Notification test").await;
    submit(client, id, "1").await;
    id
}

async fn smtp_instance(server: &SmtpServer, tls: &str, ca_file: &std::path::Path) -> Instance {
    let port = server.port.to_string();
    let instance = Instance::configure(
        Mode::Deployment,
        &[
            ("REFERENCE_TRUSTED_PROXIES", "192.0.2.10"),
            ("REFERENCE_SMTP_HOST", "localhost"),
            ("REFERENCE_SMTP_PORT", &port),
            ("REFERENCE_SMTP_TLS", tls),
            ("SSL_CERT_FILE", ca_file.to_str().unwrap()),
        ],
    )
    .await;
    instance.migrate().await;
    instance.provision_deployment_accounts().await;
    instance
}

fn captured(instance: &Instance, intent_id: i64) -> Option<Value> {
    let path = instance
        .capture
        .path
        .join(format!("intent-{intent_id}.json"));
    std::fs::read(path)
        .ok()
        .map(|bytes| serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn demo_notifications_are_captured_through_the_database_queue() {
    let instance = Instance::demo().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, DEMO_REQUESTER).await;
    let mut approver = signed_in(&instance, &web, DEMO_APPROVER).await;

    // The business transaction commits without any delivery.
    let id = submitted(&mut requester, "<b>Fish & Chips</b>").await;
    let created = intents(&instance).await;
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].kind, "SUBMITTED");
    assert_eq!(created[0].recipient, DEMO_APPROVER);
    assert_eq!(created[0].status, "PENDING");
    assert_eq!(created[0].attempts, 0);
    assert!(captured(&instance, created[0].id).is_none());
    let before = business_state(&instance).await;

    // The recovery command reserves the notification intent and dispatches a
    // job. The worker sends the notification.
    let output = deliver(&instance).await;
    assert!(output.contains("1 reserved, 1 dispatched"), "{output}");
    let sent = intent(&instance, created[0].id).await;
    assert_eq!(sent.status, "SENT");
    assert_eq!(sent.attempts, 1);
    assert_eq!(sent.error, None);
    let message = captured(&instance, sent.id).unwrap();
    assert_eq!(message["subject"], format!("Request #{id} submitted"));
    assert_eq!(message["to"], json!([DEMO_APPROVER]));
    assert_eq!(
        message["messageId"],
        format!("<intent-{}@example.test>", sent.id)
    );
    let url = format!("http://127.0.0.1:{}/requests/{id}", instance.port);
    let text = message["text"].as_str().unwrap();
    assert!(text.contains("<b>Fish & Chips</b>"), "{text}");
    assert!(text.contains(&url) && text.contains("SUBMITTED"), "{text}");
    let html = message["html"].as_str().unwrap();
    assert!(
        html.contains("&lt;b&gt;Fish &amp; Chips&lt;&#x2f;b&gt;")
            || html.contains("&lt;b&gt;Fish &amp; Chips&lt;/b&gt;"),
        "{html}"
    );
    assert!(!html.contains("<b>Fish"), "{html}");
    assert!(html.contains(&url));
    assert_eq!(business_state(&instance).await, before);

    // Nothing is due anymore, and a repeated run sends nothing.
    let output = deliver(&instance).await;
    assert!(output.contains("0 reserved, 0 dispatched"), "{output}");

    // A rejection notifies the owner with the stored reason.
    mutate(
        &mut approver,
        "POST",
        &format!("/requests/{id}/reject"),
        json!({ "revision": "2", "reason": "Too <expensive>" }),
    )
    .await
    .assert_status(303);
    deliver(&instance).await;
    let rejected = intents(&instance).await.pop().unwrap();
    assert_eq!(
        (rejected.kind.as_str(), rejected.status.as_str()),
        ("REJECTED", "SENT")
    );
    assert_eq!(rejected.recipient, DEMO_REQUESTER);
    let message = captured(&instance, rejected.id).unwrap();
    assert_eq!(message["subject"], format!("Request #{id} rejected"));
    assert!(
        message["text"]
            .as_str()
            .unwrap()
            .contains("Too <expensive>")
    );
    assert!(
        message["html"]
            .as_str()
            .unwrap()
            .contains("Too &lt;expensive&gt;")
    );

    // The demo delivery command lists and shows the captured messages.
    let listed = instance.run_ok(&["reference:demo-deliveries"]).await;
    assert!(
        listed.contains(&format!("Request #{id} submitted")),
        "{listed}"
    );
    assert!(
        listed.contains(&format!("Request #{id} rejected")),
        "{listed}"
    );
    let shown = instance
        .run_ok(&[
            "reference:demo-deliveries",
            "--intent",
            &rejected.id.to_string(),
        ])
        .await;
    assert!(shown.contains("Too <expensive>"), "{shown}");
    let missing = instance
        .run(&["reference:demo-deliveries", "--intent", "999999"])
        .await;
    assert_eq!(missing.status.code(), Some(1));

    // A duplicate job takes no action when the same notification intent is
    // already marked as sent.
    let id = submitted(&mut requester, "Duplicate").await;
    instance.run_ok(&["reference:recover-notifications"]).await;
    instance
        .db
        .execute(
            "INSERT INTO jobs (queue, payload, attempts, available_at, created_at)
             SELECT queue, payload, 0, available_at, created_at FROM jobs",
        )
        .await;
    assert_eq!(instance.db.count("SELECT count(*) FROM jobs").await, 2);
    instance.work_queue().await;
    let duplicate = intents(&instance).await.pop().unwrap();
    assert_eq!(
        (duplicate.request_id, duplicate.status.as_str()),
        (id, "SENT")
    );
    assert_eq!(duplicate.attempts, 1, "only one job claimed the intent");
    assert_eq!(instance.db.count("SELECT count(*) FROM jobs").await, 0);
    let files = std::fs::read_dir(&instance.capture.path).unwrap().count();
    assert_eq!(files, 3, "one record per intent and no temporary files");

    // A capture write failure is recoverable and keeps the intent pending.
    let id = submitted(&mut requester, "Capture failure").await;
    // Storage is initially available when the worker starts but becomes
    // unavailable afterward.
    let worker = instance.spawn(&["queue:work", "--sleep", "1"]);
    tokio::time::sleep(Duration::from_secs(2)).await;
    let capture = instance.capture.path.clone();
    let moved = capture.with_extension("moved");
    std::fs::rename(&capture, &moved).unwrap();
    std::fs::write(&capture, b"not a directory").unwrap();
    instance.run_ok(&["reference:recover-notifications"]).await;
    let attempted = eventually(Duration::from_secs(30), || async {
        instance.db.count("SELECT count(*) FROM jobs").await == 0
            && intents(&instance).await.pop().unwrap().attempts == 1
            && intents(&instance).await.pop().unwrap().status == "PENDING"
    })
    .await;
    assert!(attempted);
    Process {
        child: worker,
        address: web.address,
    }
    .stop()
    .await;
    let failed = intents(&instance).await.pop().unwrap();
    assert_eq!(failed.request_id, id);
    assert_eq!(failed.status, "PENDING");
    assert_eq!(failed.attempts, 1);
    assert_eq!(failed.error.as_deref(), Some("TRANSPORT_UNAVAILABLE"));
    assert_eq!(retry_minutes(&instance, failed.id).await, 5);
    std::fs::remove_file(&capture).unwrap();
    std::fs::rename(&moved, &capture).unwrap();
    make_due(&instance).await;
    deliver(&instance).await;
    assert_eq!(intent(&instance, failed.id).await.status, "SENT");
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn smtp_delivery_requires_verified_starttls_and_implicit_tls() {
    for (tls, mode) in [(Tls::StartTls, "starttls"), (Tls::Implicit, "implicit")] {
        let server = SmtpServer::start(tls).await;

        // No message is delivered to an SMTP endpoint whose TLS certificate
        // cannot be verified.
        let untrusted = smtp_instance(&server, mode, &server.untrusted_ca_file).await;
        let web = untrusted.web().await;
        let mut requester = signed_in(&untrusted, &web, REQUESTER).await;
        submitted(&mut requester, "Untrusted").await;
        deliver(&untrusted).await;
        let failed = intents(&untrusted).await.pop().unwrap();
        assert_eq!(failed.status, "PENDING", "{mode}");
        assert_eq!(
            failed.error.as_deref(),
            Some("TRANSPORT_UNAVAILABLE"),
            "{mode}"
        );
        assert!(server.received().is_empty(), "{mode}");
        web.stop().await;

        // A verified endpoint accepts the message over TLS, with credentials.
        let mut instance = smtp_instance(&server, mode, &server.ca_file).await;
        instance.set("REFERENCE_SMTP_USERNAME", "reference");
        instance.set("REFERENCE_SMTP_PASSWORD", "local test secret");
        let web = instance.web().await;
        let mut requester = signed_in(&instance, &web, REQUESTER).await;
        let mut approver = signed_in(&instance, &web, APPROVER).await;
        let id = submitted(&mut requester, "Laptop").await;
        let before = business_state(&instance).await;
        deliver(&instance).await;
        let sent = intents(&instance).await.pop().unwrap();
        assert_eq!(sent.status, "SENT", "{mode}");
        let received = server.received();
        assert_eq!(received.len(), 1, "{mode}");
        assert_eq!(received[0].to, vec![format!("<{APPROVER}>")], "{mode}");
        assert!(
            received[0].from.contains("reference@example.test"),
            "{mode}"
        );
        assert!(received[0].authenticated, "{mode}");
        let data = &received[0].data;
        assert!(
            data.contains(&format!("Subject: Request #{id} submitted")),
            "{data}"
        );
        assert!(
            data.contains(&format!("Message-ID: <intent-{}@example.test>", sent.id)),
            "{data}"
        );
        assert!(
            data.contains("https://reference.example.test/requests/"),
            "{data}"
        );
        assert!(
            data.contains("text/plain") && data.contains("text/html"),
            "{data}"
        );
        assert_eq!(business_state(&instance).await, before);

        // A decision notifies only the owner.
        mutate(
            &mut approver,
            "POST",
            &format!("/requests/{id}/approve"),
            json!({ "revision": "2" }),
        )
        .await
        .assert_status(303);
        deliver(&instance).await;
        let approved = intents(&instance).await.pop().unwrap();
        assert_eq!(
            (approved.kind.as_str(), approved.status.as_str()),
            ("APPROVED", "SENT")
        );
        let received = server.received();
        assert_eq!(received.len(), 2);
        assert_eq!(received[1].to, vec![format!("<{REQUESTER}>")]);
        assert!(
            received[1]
                .data
                .contains(&format!("Subject: Request #{id} approved"))
        );
        web.stop().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn smtp_failures_follow_the_bounded_retry_policy() {
    let server = SmtpServer::start(Tls::StartTls).await;
    let instance = smtp_instance(&server, "starttls", &server.ca_file).await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;

    // After temporary rejections, delivery is retried after 5 and 15 minutes.
    // The intent is marked as failed if all attempts are unsuccessful.
    server.set_behavior(Behavior::Transient);
    submitted(&mut requester, "Transient").await;
    let id = intents(&instance).await[0].id;
    let before = business_state(&instance).await;
    deliver(&instance).await;
    let first = intent(&instance, id).await;
    assert_eq!((first.status.as_str(), first.attempts), ("PENDING", 1));
    assert_eq!(first.error.as_deref(), Some("SMTP_TEMPORARY"));
    assert_eq!(retry_minutes(&instance, id).await, 5);

    // Not yet due: nothing happens.
    let output = deliver(&instance).await;
    assert!(output.contains("0 reserved"), "{output}");
    assert_eq!(intent(&instance, id).await.attempts, 1);

    make_due(&instance).await;
    deliver(&instance).await;
    let second = intent(&instance, id).await;
    assert_eq!((second.status.as_str(), second.attempts), ("PENDING", 2));
    assert_eq!(retry_minutes(&instance, id).await, 15);

    make_due(&instance).await;
    deliver(&instance).await;
    let third = intent(&instance, id).await;
    assert_eq!((third.status.as_str(), third.attempts), ("FAILED", 3));
    assert_eq!(third.error.as_deref(), Some("SMTP_TEMPORARY"));

    // No automatic replay of a failed intent.
    make_due(&instance).await;
    let output = deliver(&instance).await;
    assert!(output.contains("0 reserved"), "{output}");
    assert!(server.received().is_empty());

    // The status command reports the notification state without disclosing
    // sensitive information.
    let status = instance
        .run_ok(&["reference:notification-status", "--status", "FAILED"])
        .await;
    assert!(
        status.contains("SMTP_TEMPORARY") && status.contains("FAILED"),
        "{status}"
    );
    assert!(
        !status.contains("Transient"),
        "no payload in the status output"
    );
    let invalid = instance
        .run(&["reference:notification-status", "--status", "LOST"])
        .await;
    assert_eq!(invalid.status.code(), Some(2));

    // An explicit retry starts a new delivery cycle. Only a failed notification
    // intent is eligible.
    server.set_behavior(Behavior::Accept);
    instance
        .run_ok(&["reference:retry-notification", &id.to_string()])
        .await;
    let requeued = intent(&instance, id).await;
    assert_eq!(
        (requeued.status.as_str(), requeued.attempts),
        ("PENDING", 0)
    );
    assert_eq!(requeued.error, None);
    deliver(&instance).await;
    assert_eq!(intent(&instance, id).await.status, "SENT");
    assert_eq!(server.received().len(), 1);
    for target in [id.to_string(), "999999".to_owned()] {
        let refused = instance
            .run(&["reference:retry-notification", &target])
            .await;
        assert_eq!(refused.status.code(), Some(2), "{target}");
    }

    // A permanent rejection causes immediate delivery failure.
    server.set_behavior(Behavior::Permanent);
    submitted(&mut requester, "Permanent").await;
    let permanent = intents(&instance).await.pop().unwrap();
    deliver(&instance).await;
    let permanent = intent(&instance, permanent.id).await;
    assert_eq!(
        (permanent.status.as_str(), permanent.attempts),
        ("FAILED", 1)
    );
    assert_eq!(permanent.error.as_deref(), Some("SMTP_PERMANENT"));

    // The request and its audit history are unchanged by any of this.
    let (requests, audits) = business_state(&instance).await;
    assert!(requests.starts_with(&before.0));
    assert_eq!(
        audits,
        before.1 + 2,
        "only the second request's creation and submission"
    );
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unresponsive_smtp_server_is_bounded_by_the_transport_timeout() {
    let server = SmtpServer::start(Tls::StartTls).await;
    server.set_behavior(Behavior::Silent);
    let instance = smtp_instance(&server, "starttls", &server.ca_file).await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    submitted(&mut requester, "Silent").await;

    let started = std::time::Instant::now();
    deliver(&instance).await;
    let elapsed = started.elapsed();
    assert!(elapsed >= Duration::from_secs(29), "{elapsed:?}");
    assert!(elapsed < Duration::from_secs(60), "{elapsed:?}");
    let timed_out = intents(&instance).await.pop().unwrap();
    assert_eq!(
        (timed_out.status.as_str(), timed_out.attempts),
        ("PENDING", 1)
    );
    assert_eq!(timed_out.error.as_deref(), Some("TRANSPORT_UNAVAILABLE"));
    assert_eq!(retry_minutes(&instance, timed_out.id).await, 5);
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn dispatch_retries_a_durable_reservation_after_the_queue_insert_fails() {
    let instance = Instance::demo().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, DEMO_REQUESTER).await;
    let request_id = submitted(&mut requester, "Dispatch failure").await;
    let due = intents(&instance).await;
    assert_eq!(due.len(), 1);
    let intent_id = due[0].id;
    assert_eq!((due[0].status.as_str(), due[0].attempts), ("PENDING", 0));
    let committed = business_state(&instance).await;
    assert_eq!(committed, (format!("{request_id}:SUBMITTED:2"), 2));
    let audit = || {
        instance
            .db
            .text("SELECT jsonb_agg(to_jsonb(a) ORDER BY id)::text FROM audit_records a")
    };
    let committed_audit = audit().await.expect("submission audit records");
    assert_eq!(
        instance.db.count("SELECT count(*) FROM notification_intents WHERE next_attempt_at <= now() AND dispatch_after <= now()").await,
        1
    );

    instance
        .db
        .execute(
            "CREATE FUNCTION reject_job_insert() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN RAISE EXCEPTION 'test queue insert failure'; END;
         $$;
         CREATE TRIGGER reject_job_insert BEFORE INSERT ON jobs
         FOR EACH ROW EXECUTE FUNCTION reject_job_insert();",
        )
        .await;
    let earliest = instance
        .db
        .text("SELECT clock_timestamp()::text")
        .await
        .unwrap();
    let output = instance.run(&["reference:recover-notifications"]).await;
    assert_eq!(output.status.code(), Some(1));
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        text.contains("1 reserved, 0 dispatched, 1 dispatch failures"),
        "{text}"
    );
    assert_eq!(instance.db.count("SELECT count(*) FROM jobs").await, 0);
    assert_eq!(intents(&instance).await, due);
    assert_eq!(business_state(&instance).await, committed);
    assert_eq!(audit().await.as_deref(), Some(committed_audit.as_str()));
    assert_eq!(
        instance
            .db
            .count(&format!(
                "SELECT count(*) FROM notification_intents WHERE id = {intent_id}
             AND dispatch_after BETWEEN '{earliest}'::timestamptz + interval '2 minutes'
                                    AND clock_timestamp() + interval '2 minutes'
             AND abs(extract(epoch FROM dispatch_after - updated_at) - 120) < 0.1"
            ))
            .await,
        1
    );

    instance
        .db
        .execute("DROP TRIGGER reject_job_insert ON jobs")
        .await;
    let text = instance.run_ok(&["reference:recover-notifications"]).await;
    assert!(text.contains("0 reserved, 0 dispatched"), "{text}");
    assert_eq!(instance.db.count("SELECT count(*) FROM jobs").await, 0);
    instance.db.execute(
        "UPDATE notification_intents SET dispatch_after = clock_timestamp() - interval '1 second'",
    ).await;
    let text = instance.run_ok(&["reference:recover-notifications"]).await;
    assert!(
        text.contains("1 reserved, 1 dispatched, 0 dispatch failures"),
        "{text}"
    );
    assert_eq!(instance.db.count("SELECT count(*) FROM jobs").await, 1);
    instance.work_queue().await;
    let sent = intent(&instance, intent_id).await;
    assert_eq!((sent.status.as_str(), sent.attempts), ("SENT", 1));
    assert!(captured(&instance, intent_id).is_some());
    assert_eq!(
        std::fs::read_dir(&instance.capture.path).unwrap().count(),
        1
    );
    assert_eq!(business_state(&instance).await, committed);
    assert_eq!(audit().await.as_deref(), Some(committed_audit.as_str()));
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_duplicate_worker_skips_an_intent_during_transport_and_after_delivery() {
    let server = SmtpServer::start(Tls::StartTls).await;
    server.set_behavior(Behavior::PauseBeforeAcceptance);
    let instance = smtp_instance(&server, "starttls", &server.ca_file).await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    submitted(&mut requester, "Competing deliveries").await;
    let intent_id = intents(&instance).await[0].id;
    instance.run_ok(&["reference:recover-notifications"]).await;
    let payload = instance.db.text("SELECT payload FROM jobs").await.unwrap();
    let queue = instance.db.text("SELECT queue FROM jobs").await.unwrap();
    let duplicate = || async {
        instance
            .db
            .client()
            .execute(
                "INSERT INTO jobs (queue, payload, attempts, available_at, created_at)
             VALUES ($1, $2, 0, now(), now())",
                &[&queue, &payload],
            )
            .await
            .unwrap();
    };
    duplicate().await;
    let args = ["queue:work", "--max-jobs", "1", "--stop-when-empty"];
    let mut first = instance.spawn(&args);
    tokio::time::timeout(
        Duration::from_secs(10),
        server.delivery_pause.waiting.notified(),
    )
    .await
    .expect("first worker reached the TLS transport");
    let claim = || {
        instance
            .db
            .text("SELECT claim_token::text FROM notification_intents")
    };
    let token = claim()
        .await
        .expect("first worker holds the delivery claim");
    let processing = intent(&instance, intent_id).await;
    assert_eq!(
        (processing.status.as_str(), processing.attempts),
        ("PROCESSING", 1)
    );
    assert_eq!(server.connections(), 1);
    assert!(server.received().is_empty());
    let held = Untouched::capture(&instance, intent_id).await;
    let output = tokio::time::timeout(Duration::from_secs(10), instance.run(&args))
        .await
        .expect("second worker finished while the transport was paused");
    let during = skipped(&output, intent_id);
    assert_eq!(Untouched::capture(&instance, intent_id).await, held);
    assert_eq!(instance.db.count("SELECT count(*) FROM jobs").await, 1);
    assert_eq!(server.connections(), 1);
    assert!(server.received().is_empty());
    assert_eq!(claim().await, Some(token));
    assert_eq!(intent(&instance, intent_id).await, processing);

    server.delivery_pause.release.notify_one();
    let status = tokio::time::timeout(Duration::from_secs(10), first.wait())
        .await
        .expect("first worker finished")
        .unwrap();
    assert!(status.success());
    let sent = intent(&instance, intent_id).await;
    assert_eq!((sent.status.as_str(), sent.attempts), ("SENT", 1));
    assert_eq!(server.received().len(), 1);
    duplicate().await;
    let before = Untouched::capture(&instance, intent_id).await;
    let output = tokio::time::timeout(Duration::from_secs(10), instance.run(&args))
        .await
        .expect("the replayed job finished");
    let after = skipped(&output, intent_id);
    assert_ne!(during, after, "each execution has its own identifier");
    assert_eq!(Untouched::capture(&instance, intent_id).await, before);
    assert_eq!(intent(&instance, intent_id).await, sent);
    assert_eq!(instance.db.count("SELECT count(*) FROM jobs").await, 0);
    assert_eq!(server.connections(), 1);
    assert_eq!(server.received().len(), 1);
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn claims_are_exclusive_and_interrupted_attempts_are_recovered() {
    let server = SmtpServer::start(Tls::StartTls).await;
    let instance = smtp_instance(&server, "starttls", &server.ca_file).await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    for title in ["Expired", "Exhausted", "Live", "Uncertain"] {
        submitted(&mut requester, title).await;
    }
    let ids: Vec<i64> = intents(&instance)
        .await
        .iter()
        .map(|intent| intent.id)
        .collect();
    let (expired, exhausted, live, uncertain) = (ids[0], ids[1], ids[2], ids[3]);

    // Expired claims represent interrupted delivery attempts. Active claims
    // remain unchanged.
    instance
        .db
        .execute(&format!(
            "UPDATE notification_intents
             SET status = 'PROCESSING', claim_token = gen_random_uuid(), next_attempt_at = NULL,
                 dispatch_after = NULL, attempt_count = CASE id WHEN {exhausted} THEN 3 ELSE 1 END,
                 claim_expires_at = CASE id WHEN {live} THEN now() + interval '2 minutes'
                                    ELSE now() - interval '1 second' END
             WHERE id IN ({expired}, {exhausted}, {live})"
        ))
        .await;
    let output = instance.run_ok(&["reference:recover-notifications"]).await;
    assert!(
        output.contains("2 expired claims recovered (1 retried, 1 failed)"),
        "{output}"
    );
    let recovered = intent(&instance, expired).await;
    assert_eq!(
        (recovered.status.as_str(), recovered.error.as_deref()),
        ("PENDING", Some("INTERRUPTED"))
    );
    assert_eq!(retry_minutes(&instance, expired).await, 5);
    let failed = intent(&instance, exhausted).await;
    assert_eq!(
        (failed.status.as_str(), failed.error.as_deref()),
        ("FAILED", Some("INTERRUPTED"))
    );
    let still = intent(&instance, live).await;
    assert_eq!((still.status.as_str(), still.attempts), ("PROCESSING", 1));

    // The notification intent with an uncertain delivery outcome was reserved,
    // and its job was dispatched. A duplicate job does not send another message
    // if the intent is already claimed or marked as sent.
    instance
        .db
        .execute(
            "INSERT INTO jobs (queue, payload, attempts, available_at, created_at)
             SELECT queue, payload, 0, available_at, created_at FROM jobs",
        )
        .await;
    instance.work_queue().await;
    assert_eq!(intent(&instance, uncertain).await.status, "SENT");
    assert_eq!(server.received().len(), 1);

    // If recording the delivery result fails after the server accepts the
    // message, the claim remains until it expires. Recovery then retries
    // delivery, so the message may be sent twice.
    submitted(&mut requester, "Lost result").await;
    let lost = intents(&instance).await.pop().unwrap().id;
    instance
        .db
        .execute(
            "CREATE FUNCTION refuse_sent() RETURNS trigger LANGUAGE plpgsql AS $$
             BEGIN IF NEW.status = 'SENT' THEN RAISE EXCEPTION 'injected failure'; END IF; RETURN NEW; END $$;
             CREATE TRIGGER refuse_sent BEFORE UPDATE ON notification_intents
             FOR EACH ROW EXECUTE FUNCTION refuse_sent();",
        )
        .await;
    deliver(&instance).await;
    let processing = intent(&instance, lost).await;
    assert_eq!(
        (processing.status.as_str(), processing.attempts),
        ("PROCESSING", 1)
    );
    assert_eq!(server.received().len(), 2);
    instance
        .db
        .execute("DROP TRIGGER refuse_sent ON notification_intents; DROP FUNCTION refuse_sent();")
        .await;
    instance
        .db
        .execute(&format!(
            "UPDATE notification_intents SET claim_expires_at = now() - interval '1 second' WHERE id = {lost}"
        ))
        .await;
    instance.run_ok(&["reference:recover-notifications"]).await;
    assert_eq!(
        intent(&instance, lost).await.error.as_deref(),
        Some("INTERRUPTED")
    );
    make_due(&instance).await;
    deliver(&instance).await;
    let resent = intent(&instance, lost).await;
    assert_eq!((resent.status.as_str(), resent.attempts), ("SENT", 2));
    let copies = server
        .received()
        .iter()
        .filter(|message| {
            message
                .data
                .contains(&format!("Message-ID: <intent-{lost}@example.test>"))
        })
        .count();
    assert_eq!(
        copies, 2,
        "a duplicate delivery is the documented limitation"
    );
    assert_eq!(intent(&instance, expired).await.status, "SENT");
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn reminders_are_created_once_and_cancelled_by_decisions() {
    let server = SmtpServer::start(Tls::StartTls).await;
    let instance = smtp_instance(&server, "starttls", &server.ca_file).await;
    provision(&instance, SECOND_APPROVER, "Sam Second", "APPROVER").await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let mut approver = signed_in(&instance, &web, APPROVER).await;

    let due = submitted(&mut requester, "Due").await;
    let recent = submitted(&mut requester, "Recent").await;
    let decided = submitted(&mut requester, "Decided").await;
    let draft = create_request(&mut requester, "Draft", "Never submitted").await;
    mutate(
        &mut approver,
        "POST",
        &format!("/requests/{decided}/approve"),
        json!({ "revision": "2" }),
    )
    .await
    .assert_status(303);
    age(&instance, &format!("{due}, {decided}"), "2 days").await;
    let before = business_state(&instance).await;

    // Overlapping scans create one reminder per approver for the due request.
    let (first, second) = tokio::join!(
        instance.run(&["reference:reminders"]),
        instance.run(&["reference:reminders"]),
    );
    assert!(first.status.success() && second.status.success());
    instance.run_ok(&["reference:reminders"]).await;
    let reminders: Vec<Intent> = intents(&instance)
        .await
        .into_iter()
        .filter(|intent| intent.kind == "REMINDER")
        .collect();
    assert_eq!(reminders.len(), 2);
    assert!(
        reminders
            .iter()
            .all(|intent| intent.request_id == due && intent.status == "PENDING")
    );
    let mut recipients: Vec<&str> = reminders
        .iter()
        .map(|intent| intent.recipient.as_str())
        .collect();
    recipients.sort_unstable();
    assert_eq!(recipients, vec![APPROVER, SECOND_APPROVER]);
    assert_eq!(
        business_state(&instance).await,
        before,
        "reminders change no business state"
    );
    let _ = (recent, draft);

    // Reminders are delivered with their own subject.
    deliver(&instance).await;
    let sent: Vec<String> = server
        .received()
        .iter()
        .filter(|message| message.data.contains("awaiting decision"))
        .map(|message| message.to.join(","))
        .collect();
    assert_eq!(sent.len(), 2, "one reminder per approver");
    assert!(server.received().iter().any(|message| {
        message
            .data
            .contains(&format!("Subject: Request #{due} awaiting decision"))
    }));

    // A decision cancels pending reminders in its transaction, and a later
    // scan creates none.
    let pending = submitted(&mut requester, "Pending reminder").await;
    age(&instance, &pending.to_string(), "2 days").await;
    instance.run_ok(&["reference:reminders"]).await;
    // Hold one reminder as an interrupted in-flight claim.
    let pending_reminders: Vec<i64> = intents(&instance)
        .await
        .iter()
        .filter(|intent| intent.request_id == pending && intent.kind == "REMINDER")
        .map(|intent| intent.id)
        .collect();
    assert_eq!(pending_reminders.len(), 2);
    let in_flight = pending_reminders[0];
    instance
        .db
        .execute(&format!(
            "UPDATE notification_intents
             SET status = 'PROCESSING', claim_token = gen_random_uuid(), attempt_count = 1,
                 next_attempt_at = NULL, dispatch_after = NULL,
                 claim_expires_at = now() - interval '1 second'
             WHERE id = {in_flight}"
        ))
        .await;
    mutate(
        &mut approver,
        "POST",
        &format!("/requests/{pending}/reject"),
        json!({ "revision": "2", "reason": "No" }),
    )
    .await
    .assert_status(303);
    assert_eq!(
        intent(&instance, pending_reminders[1]).await.status,
        "CANCELLED"
    );
    assert_eq!(intent(&instance, in_flight).await.status, "PROCESSING");
    instance.run_ok(&["reference:reminders"]).await;
    assert_eq!(
        instance
            .db
            .count(&format!(
                "SELECT count(*) FROM notification_intents WHERE request_id = {pending} AND kind = 'REMINDER'"
            ))
            .await,
        2
    );

    // The recovered claim is rechecked and cancelled before another send.
    let delivered = server.received().len();
    instance.run_ok(&["reference:recover-notifications"]).await;
    make_due(&instance).await;
    deliver(&instance).await;
    assert_eq!(intent(&instance, in_flight).await.status, "CANCELLED");
    let reminders_sent = server
        .received()
        .iter()
        .skip(delivered)
        .filter(|message| message.data.contains("awaiting decision"))
        .count();
    assert_eq!(reminders_sent, 0);

    // An explicit retry cancels a failed reminder if its request has already
    // been approved or rejected.
    instance
        .db
        .execute(&format!(
            "UPDATE notification_intents
             SET status = 'FAILED', last_error_code = 'SMTP_PERMANENT', next_attempt_at = NULL,
                 dispatch_after = NULL, claim_token = NULL, claim_expires_at = NULL
             WHERE id = {in_flight}"
        ))
        .await;
    instance
        .run_ok(&["reference:retry-notification", &in_flight.to_string()])
        .await;
    assert_eq!(intent(&instance, in_flight).await.status, "CANCELLED");
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_scheduler_and_worker_deliver_notifications_and_reminders() {
    let instance = Instance::demo().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, DEMO_REQUESTER).await;
    let id = submitted(&mut requester, "Scheduled").await;
    age(&instance, &id.to_string(), "61 seconds").await;

    let scheduler = instance.spawn(&["schedule:work"]);
    let worker = instance.spawn(&["queue:work", "--sleep", "1"]);
    let processes = [
        Process {
            child: scheduler,
            address: web.address,
        },
        Process {
            child: worker,
            address: web.address,
        },
    ];

    // Within two scheduler minutes the submission and the reminder for the
    // demo approver are delivered, without any manual command.
    let delivered = eventually(Duration::from_secs(150), || async {
        let all = intents(&instance).await;
        all.len() == 2 && all.iter().all(|intent| intent.status == "SENT")
    })
    .await;
    let all = intents(&instance).await;
    assert!(delivered, "{all:?}");
    let kinds: Vec<&str> = all.iter().map(|intent| intent.kind.as_str()).collect();
    assert_eq!(kinds, vec!["SUBMITTED", "REMINDER"]);
    for intent in &all {
        assert!(captured(&instance, intent.id).is_some());
    }
    let reminder = captured(&instance, all[1].id).unwrap();
    assert_eq!(
        reminder["subject"],
        format!("Request #{id} awaiting decision")
    );
    for process in processes {
        process.stop().await;
    }
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restarted_scheduler_processes_existing_work_once() {
    let instance = Instance::demo().await;
    let web = instance.web().await;
    let log_dir = support::Directory::create("scheduler");
    let first_log = log_dir.path.join("before.log");
    let mut scheduler = instance.spawn_logged(&["schedule:work"], &first_log);
    let reminder_scans = |path: &std::path::Path| {
        std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .filter(|line| {
                line.contains("reference:reminders") && line.contains("Scheduled task completed.")
            })
            .count()
    };
    assert!(
        eventually(Duration::from_secs(75), || async {
            reminder_scans(&first_log) >= 1
        })
        .await
    );
    scheduler.kill().await.unwrap();

    let mut requester = signed_in(&instance, &web, DEMO_REQUESTER).await;
    let request_id = submitted(&mut requester, "Submitted during scheduler downtime").await;
    age(&instance, &request_id.to_string(), "61 seconds").await;
    let committed = business_state(&instance).await;
    assert_eq!(committed, (format!("{request_id}:SUBMITTED:2"), 2));
    let pending = intents(&instance).await;
    assert_eq!(pending.len(), 1);
    assert_eq!(
        (pending[0].kind.as_str(), pending[0].status.as_str()),
        ("SUBMITTED", "PENDING")
    );
    assert_eq!(
        instance.db.count("SELECT count(*) FROM notification_intents WHERE next_attempt_at <= now() AND dispatch_after <= now()").await,
        1
    );
    assert_eq!(instance.db.count("SELECT count(*) FROM jobs").await, 0);
    assert!(captured(&instance, pending[0].id).is_none());

    let second_log = log_dir.path.join("after.log");
    let mut scheduler = instance.spawn_logged(&["schedule:work"], &second_log);
    let mut worker = instance.spawn(&["queue:work", "--sleep", "1"]);
    let delivered = eventually(Duration::from_secs(155), || async {
        reminder_scans(&second_log) >= 2
            && intents(&instance)
                .await
                .iter()
                .all(|row| row.status == "SENT")
    })
    .await;
    assert!(
        delivered,
        "{}",
        std::fs::read_to_string(second_log).unwrap()
    );
    let all = intents(&instance).await;
    assert_eq!(all.len(), 2);
    assert_eq!((all[0].id, all[0].attempts), (pending[0].id, 1));
    let reminder = &all[1];
    assert_eq!(
        (
            reminder.request_id,
            reminder.kind.as_str(),
            reminder.recipient.as_str(),
            reminder.attempts
        ),
        (request_id, "REMINDER", DEMO_APPROVER, 1)
    );
    assert_eq!(
        instance
            .db
            .text("SELECT occurrence_key FROM notification_intents WHERE kind = 'REMINDER'")
            .await
            .as_deref(),
        Some("first-reminder")
    );
    assert_eq!(
        captured(&instance, reminder.id).unwrap()["to"],
        json!([DEMO_APPROVER])
    );
    assert!(captured(&instance, pending[0].id).is_some());
    assert_eq!(
        std::fs::read_dir(&instance.capture.path).unwrap().count(),
        2
    );
    assert_eq!(business_state(&instance).await, committed);
    scheduler.kill().await.unwrap();
    worker.kill().await.unwrap();
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_persisted_recipient_is_a_permanent_delivery_failure() {
    let server = SmtpServer::start(Tls::StartTls).await;
    let instance = smtp_instance(&server, "starttls", &server.ca_file).await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    submitted(&mut requester, "Invalid recipient").await;
    submitted(&mut requester, "Valid recipient").await;
    let created = intents(&instance).await;
    let (invalid, valid) = (created[0].id, created[1].id);
    instance
        .db
        .execute(&format!(
            "UPDATE notification_intents SET recipient_email = 'bad address' WHERE id = {invalid}"
        ))
        .await;
    let before = business_state(&instance).await;
    let audits = instance
        .db
        .text("SELECT jsonb_agg(to_jsonb(a) ORDER BY id)::text FROM audit_records a")
        .await;

    // The recipient fails before any connection and never enters the retry
    // cycle. The valid recipient is delivered as before.
    let output = deliver(&instance).await;
    assert!(output.contains("2 reserved, 2 dispatched"), "{output}");
    let failed = intent(&instance, invalid).await;
    assert_eq!(
        (
            failed.status.as_str(),
            failed.attempts,
            failed.error.as_deref()
        ),
        ("FAILED", 1, Some("SMTP_PERMANENT"))
    );
    assert_eq!(
        instance
            .db
            .count(&format!(
                "SELECT count(*) FROM notification_intents WHERE id = {invalid}
                 AND next_attempt_at IS NULL AND dispatch_after IS NULL"
            ))
            .await,
        1
    );
    let sent = intent(&instance, valid).await;
    assert_eq!((sent.status.as_str(), sent.attempts), ("SENT", 1));
    assert_eq!(
        server.connections(),
        1,
        "only the valid recipient connected"
    );
    let received = server.received();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].to, vec![format!("<{APPROVER}>")]);
    make_due(&instance).await;
    let output = deliver(&instance).await;
    assert!(output.contains("0 reserved"), "{output}");
    assert_eq!(intent(&instance, invalid).await, failed);
    assert_eq!(business_state(&instance).await, before);
    assert_eq!(
        instance
            .db
            .text("SELECT jsonb_agg(to_jsonb(a) ORDER BY id)::text FROM audit_records a")
            .await,
        audits
    );
    web.stop().await;

    // A valid host on an unused local port is a recoverable transport
    // failure.
    let unused = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = unused.local_addr().unwrap().port().to_string();
    drop(unused);
    let mut unreachable = smtp_instance(&server, "starttls", &server.ca_file).await;
    unreachable.set("REFERENCE_SMTP_PORT", &port);
    let web = unreachable.web().await;
    let mut requester = signed_in(&unreachable, &web, REQUESTER).await;
    submitted(&mut requester, "Unreachable").await;
    let id = intents(&unreachable).await[0].id;
    deliver(&unreachable).await;
    let pending = intent(&unreachable, id).await;
    assert_eq!(
        (
            pending.status.as_str(),
            pending.attempts,
            pending.error.as_deref()
        ),
        ("PENDING", 1, Some("TRANSPORT_UNAVAILABLE"))
    );
    assert_eq!(retry_minutes(&unreachable, id).await, 5);
    assert_eq!(server.connections(), 1);
    web.stop().await;
}

/// The structured fields of each event with the message in a standard error
/// log, in the native text or JSON format.
fn completion_events(log: &str, message: &str) -> Vec<BTreeMap<String, Value>> {
    log.lines()
        .filter(|line| line.contains(message))
        .map(|line| {
            if let Ok(Value::Object(object)) = serde_json::from_str::<Value>(line) {
                assert_eq!(object["message"], message, "{line}");
                let fields = object["fields"]
                    .as_object()
                    .expect("structured JSON fields");
                return fields
                    .iter()
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect();
            }
            text_fields(line.split_once(message).unwrap().1)
        })
        .collect()
}

/// The `name=value` fields that follow the message on a native text line.
/// Quoted values are strings and bare numbers are numbers.
fn text_fields(text: &str) -> BTreeMap<String, Value> {
    let mut fields = BTreeMap::new();
    let mut rest = text.trim_start();
    while let Some((name, after)) = rest.split_once('=') {
        let (value, remaining) = if let Some(quoted) = after.strip_prefix('"') {
            let mut end = 0;
            let mut escaped = false;
            for (index, character) in quoted.char_indices() {
                match character {
                    '\\' if !escaped => escaped = true,
                    '"' if !escaped => {
                        end = index;
                        break;
                    }
                    _ => escaped = false,
                }
            }
            (Value::String(quoted[..end].to_owned()), &quoted[end + 1..])
        } else {
            let end = after.find(' ').unwrap_or(after.len());
            let bare = &after[..end];
            let value = bare
                .parse::<u64>()
                .map_or_else(|_| Value::String(bare.to_owned()), Value::from);
            (value, &after[end..])
        };
        fields.insert(name.trim().to_owned(), value);
        rest = remaining.trim_start();
    }
    fields
}

/// The single completion event of a one-shot run in its standard error.
/// Standard output carries no event.
fn single_event(output: &Output, message: &str) -> BTreeMap<String, Value> {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.contains(message), "{stdout}");
    let mut events = completion_events(&stderr, message);
    assert_eq!(events.len(), 1, "{stderr}");
    let event = events.pop().unwrap();
    assert!(
        event["correlation_id"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    );
    assert!(event["duration_ms"].is_u64(), "{event:?}");
    event
}

/// Run the queued jobs that exist now and return the job's completion.
async fn job_completion(instance: &Instance) -> (BTreeMap<String, Value>, String) {
    let output = instance.run(&["queue:work", "--stop-when-empty"]).await;
    assert!(output.status.success());
    let event = single_event(&output, "Notification job completed.");
    assert_eq!(event["operation"], "notification.deliver");
    let log = String::from_utf8_lossy(&output.stderr).into_owned()
        + &String::from_utf8_lossy(&output.stdout);
    (event, log)
}

/// The records that a skipped notification job must leave unchanged: every
/// column of the intent, the requests and audit records, and the failed jobs.
#[derive(Debug, PartialEq, Eq)]
struct Untouched {
    intent: Option<String>,
    requests: Option<String>,
    audits: Option<String>,
    failed_jobs: i64,
}

impl Untouched {
    async fn capture(instance: &Instance, intent_id: i64) -> Self {
        Self {
            intent: instance
                .db
                .text(&format!(
                    "SELECT to_jsonb(n)::text FROM notification_intents n WHERE id = {intent_id}"
                ))
                .await,
            requests: instance
                .db
                .text("SELECT jsonb_agg(to_jsonb(r) ORDER BY id)::text FROM requests r")
                .await,
            audits: instance
                .db
                .text("SELECT jsonb_agg(to_jsonb(a) ORDER BY id)::text FROM audit_records a")
                .await,
            failed_jobs: instance.db.count("SELECT count(*) FROM failed_jobs").await,
        }
    }
}

/// Require a skipped completion of the intent without an attempt or a
/// failure category, and return its execution identifier.
fn assert_skipped(event: &BTreeMap<String, Value>, intent_id: i64) -> String {
    assert_eq!(event["operation"], "notification.deliver", "{event:?}");
    assert_eq!(event["intent.id"], intent_id, "{event:?}");
    assert_eq!(event["result"], "skipped", "{event:?}");
    assert!(event.get("attempt").is_none_or(Value::is_null), "{event:?}");
    assert!(
        event.get("error.category").is_none_or(Value::is_null),
        "{event:?}"
    );
    event["correlation_id"].as_str().unwrap().to_owned()
}

/// Require a worker run that exited normally with one skipped completion of
/// the intent, and return its execution identifier.
fn skipped(output: &Output, intent_id: i64) -> String {
    assert!(output.status.success(), "{output:?}");
    assert_skipped(
        &single_event(output, "Notification job completed."),
        intent_id,
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn delivery_and_scheduled_completion_logs_are_structured() {
    const TITLE: &str = "Canary title 61aa";
    for json_format in [false, true] {
        let server = SmtpServer::start(Tls::StartTls).await;
        let mut instance = smtp_instance(&server, "starttls", &server.ca_file).await;
        instance.set("REFERENCE_SMTP_USERNAME", "reference");
        instance.set("REFERENCE_SMTP_PASSWORD", "canary smtp secret 2b7c");
        if json_format {
            instance.set("LOG_FORMAT", "json");
        }
        let web = instance.web().await;
        let mut requester = signed_in(&instance, &web, REQUESTER).await;
        let mut logs = String::new();
        let mut ids = BTreeSet::new();
        let mut check = |event: &BTreeMap<String, Value>,
                         intent_id: i64,
                         result: &str,
                         attempt: Option<u64>,
                         category: Option<&str>| {
            assert!(
                ids.insert(event["correlation_id"].as_str().unwrap().to_owned()),
                "a repeated execution identifier {event:?}"
            );
            assert_eq!(event["intent.id"], intent_id, "{event:?}");
            assert_eq!(event["result"], result, "{event:?}");
            assert_eq!(
                event.get("attempt").and_then(Value::as_u64),
                attempt,
                "{event:?}"
            );
            assert_eq!(
                event.get("error.category").and_then(Value::as_str),
                category,
                "{event:?}"
            );
        };

        // A delivered message, a permanent rejection, and a recoverable
        // temporary rejection. A replay of each job skips without an attempt,
        // a failure category, or any change.
        for (behavior, result, category, status) in [
            (Behavior::Accept, "sent", None, "SENT"),
            (
                Behavior::Permanent,
                "failed",
                Some("SMTP_PERMANENT"),
                "FAILED",
            ),
            (
                Behavior::Transient,
                "retrying",
                Some("SMTP_TEMPORARY"),
                "PENDING",
            ),
        ] {
            server.set_behavior(behavior);
            submitted(&mut requester, TITLE).await;
            let id = intents(&instance).await.pop().unwrap().id;
            instance.run_ok(&["reference:recover-notifications"]).await;
            let queue = instance.db.text("SELECT queue FROM jobs").await.unwrap();
            let payload = instance.db.text("SELECT payload FROM jobs").await.unwrap();
            let (event, log) = job_completion(&instance).await;
            check(&event, id, result, Some(1), category);
            logs.push_str(&log);
            let delivered = intent(&instance, id).await;
            assert_eq!(
                (
                    delivered.status.as_str(),
                    delivered.attempts,
                    delivered.error.as_deref()
                ),
                (status, 1, category)
            );
            if status == "PENDING" {
                assert_eq!(retry_minutes(&instance, id).await, 5);
            }

            let before = Untouched::capture(&instance, id).await;
            let traffic = (server.connections(), server.received().len());
            instance
                .db
                .client()
                .execute(
                    "INSERT INTO jobs (queue, payload, attempts, available_at, created_at)
                     VALUES ($1, $2, 0, now(), now())",
                    &[&queue, &payload],
                )
                .await
                .unwrap();
            let (event, log) = job_completion(&instance).await;
            assert_skipped(&event, id);
            check(&event, id, "skipped", None, None);
            logs.push_str(&log);
            assert_eq!(Untouched::capture(&instance, id).await, before);
            assert_eq!(instance.db.count("SELECT count(*) FROM jobs").await, 0);
            assert_eq!((server.connections(), server.received().len()), traffic);
        }

        // A failure to record the accepted delivery is an operation error,
        // not a sent message.
        server.set_behavior(Behavior::Accept);
        submitted(&mut requester, TITLE).await;
        let lost = intents(&instance).await.pop().unwrap().id;
        instance.run_ok(&["reference:recover-notifications"]).await;
        instance
            .db
            .execute(
                "CREATE FUNCTION refuse_sent() RETURNS trigger LANGUAGE plpgsql AS $$
                 BEGIN IF NEW.status = 'SENT' THEN RAISE EXCEPTION 'injected failure'; END IF; RETURN NEW; END $$;
                 CREATE TRIGGER refuse_sent BEFORE UPDATE ON notification_intents
                 FOR EACH ROW EXECUTE FUNCTION refuse_sent();",
            )
            .await;
        let (event, log) = job_completion(&instance).await;
        instance
            .db
            .execute(
                "DROP TRIGGER refuse_sent ON notification_intents; DROP FUNCTION refuse_sent();",
            )
            .await;
        check(
            &event,
            lost,
            "error",
            Some(1),
            Some("NOTIFICATION_OPERATION_FAILED"),
        );
        assert_eq!(intent(&instance, lost).await.status, "PROCESSING");
        logs.push_str(&log);
        web.stop().await;

        // Each scheduled task invocation has its own identifier. Failed
        // dispatches and deferred cleanup are partial failures, and the next
        // invocation continues.
        let blocked = "7d2f4f0e-2d4b-4c8a-9a51-3c1e0f6b8a10";
        let object = instance.storage.path.join("attachments").join(blocked);
        std::fs::create_dir_all(&object).unwrap();
        std::fs::write(object.join("blocker"), b"x").unwrap();
        instance
            .db
            .execute(&format!(
                "INSERT INTO file_objects (storage_key, state, created_at, cleanup_after)
                 VALUES ('{blocked}', 'DELETE_PENDING', now(), now() - interval '1 second');
                 UPDATE notification_intents SET status = 'PENDING', claim_token = NULL,
                     claim_expires_at = NULL, next_attempt_at = now(), dispatch_after = now()
                 WHERE id = {lost};
                 CREATE FUNCTION reject_job_insert() RETURNS trigger LANGUAGE plpgsql AS $$
                 BEGIN RAISE EXCEPTION 'test queue insert failure'; END; $$;
                 CREATE TRIGGER reject_job_insert BEFORE INSERT ON jobs
                 FOR EACH ROW EXECUTE FUNCTION reject_job_insert();"
            ))
            .await;
        let mut scheduled = Vec::new();
        for round in 0..2 {
            if round == 1 {
                std::fs::remove_dir_all(&object).unwrap();
                instance
                    .db
                    .execute(
                        "DROP TRIGGER reject_job_insert ON jobs; DROP FUNCTION reject_job_insert();
                         UPDATE file_objects SET cleanup_after = now() - interval '1 second';
                         UPDATE notification_intents SET dispatch_after = now() - interval '1 second'
                         WHERE status = 'PENDING' AND next_attempt_at <= now();",
                    )
                    .await;
            }
            let output = instance.run(&["schedule:run"]).await;
            assert!(output.status.success(), "{output:?}");
            let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
            assert!(
                !String::from_utf8_lossy(&output.stdout).contains("Scheduled task completed."),
                "completion events belong to standard error"
            );
            let events = completion_events(&stderr, "Scheduled task completed.");
            assert_eq!(events.len(), 3, "{stderr}");
            logs.push_str(&stderr);
            logs.push_str(&String::from_utf8_lossy(&output.stdout));
            scheduled.extend(events.into_iter().map(|event| (round, event)));
        }
        let find = |round: usize, task: &str| {
            let matching: Vec<_> = scheduled
                .iter()
                .filter(|(r, event)| *r == round && event["operation"] == task)
                .map(|(_, event)| event.clone())
                .collect();
            assert_eq!(matching.len(), 1, "{task} in round {round}");
            matching.into_iter().next().unwrap()
        };
        for (round, task, result, category, counts) in [
            (
                0,
                "reference:reminders",
                "completed",
                None,
                vec![("created", 0)],
            ),
            (
                0,
                "reference:recover-notifications",
                "partial_failure",
                Some("DISPATCH_FAILED"),
                vec![("reserved", 1), ("dispatched", 0), ("dispatch_failures", 1)],
            ),
            (
                0,
                "reference:cleanup-attachments",
                "partial_failure",
                Some("STORAGE_UNAVAILABLE"),
                vec![("removed", 0), ("deferred", 1)],
            ),
            (
                1,
                "reference:reminders",
                "completed",
                None,
                vec![("created", 0)],
            ),
            (
                1,
                "reference:recover-notifications",
                "completed",
                None,
                vec![("reserved", 1), ("dispatched", 1), ("dispatch_failures", 0)],
            ),
            (
                1,
                "reference:cleanup-attachments",
                "completed",
                None,
                vec![("removed", 1), ("deferred", 0)],
            ),
        ] {
            let event = find(round, task);
            assert_eq!(event["task"], task, "{event:?}");
            assert!(event["duration_ms"].is_u64(), "{event:?}");
            assert_eq!(event["result"], result, "{event:?}");
            assert_eq!(
                event.get("error.category").and_then(Value::as_str),
                category,
                "{event:?}"
            );
            for (name, value) in counts {
                assert_eq!(event[name], value, "{name} in {event:?}");
            }
            assert!(
                ids.insert(event["correlation_id"].as_str().unwrap().to_owned()),
                "a repeated invocation identifier {event:?}"
            );
        }
        assert_eq!(instance.db.count("SELECT count(*) FROM jobs").await, 1);
        assert_eq!(
            instance.db.count("SELECT count(*) FROM file_objects").await,
            0
        );

        // No message content, address, credential, or connection detail
        // reaches the logs.
        for canary in [
            TITLE,
            REQUESTER,
            APPROVER,
            PASSWORD,
            "canary smtp secret 2b7c",
            instance.env["APP_KEY"].as_str(),
            instance.env["DATABASE_URL"].as_str(),
            "postgres://",
        ] {
            assert!(!logs.contains(canary), "{canary:?} leaked: {logs}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_queued_cancelled_reminder_completes_without_failure() {
    let server = SmtpServer::start(Tls::StartTls).await;
    let instance = smtp_instance(&server, "starttls", &server.ca_file).await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let request_id = submitted(&mut requester, "Cancelled reminder").await;
    deliver(&instance).await;
    let submission = intents(&instance).await;
    assert_eq!(submission.len(), 1);
    assert_eq!(submission[0].status, "SENT");
    assert_eq!(server.received().len(), 1);

    // A reminder is created and its job is queued.
    age(&instance, &request_id.to_string(), "2 days").await;
    instance.run_ok(&["reference:reminders"]).await;
    instance.run_ok(&["reference:recover-notifications"]).await;
    let reminders: Vec<Intent> = intents(&instance)
        .await
        .into_iter()
        .filter(|row| row.kind == "REMINDER" && row.request_id == request_id)
        .collect();
    assert_eq!(reminders.len(), 1);
    assert_eq!(reminders[0].status, "PENDING");
    let reminder = reminders[0].id;
    assert_eq!(instance.db.count("SELECT count(*) FROM jobs").await, 1);

    // The decision cancels the reminder while its job remains queued.
    let mut approver = signed_in(&instance, &web, APPROVER).await;
    mutate(
        &mut approver,
        "POST",
        &format!("/requests/{request_id}/approve"),
        json!({ "revision": "2" }),
    )
    .await
    .assert_status(303);
    let cancelled = intent(&instance, reminder).await;
    assert_eq!(
        (cancelled.status.as_str(), cancelled.attempts),
        ("CANCELLED", 0)
    );
    assert_eq!(
        instance
            .db
            .count(&format!(
                "SELECT count(*) FROM notification_intents WHERE id = {reminder}
                 AND next_attempt_at IS NULL AND dispatch_after IS NULL"
            ))
            .await,
        1
    );
    assert_eq!(instance.db.count("SELECT count(*) FROM jobs").await, 1);
    let decision = intents(&instance).await.pop().unwrap();
    assert_eq!(
        (decision.kind.as_str(), decision.status.as_str()),
        ("APPROVED", "PENDING")
    );

    // The queued reminder job completes normally without a delivery.
    let all = "SELECT count(*)::text || ':' || jsonb_agg(to_jsonb(n) ORDER BY id)::text
               FROM notification_intents n";
    let before = Untouched::capture(&instance, reminder).await;
    let notifications = instance.db.text(all).await;
    let traffic = (server.connections(), server.received().len());
    let (event, _) = job_completion(&instance).await;
    assert_skipped(&event, reminder);
    assert_eq!(Untouched::capture(&instance, reminder).await, before);
    assert_eq!(instance.db.text(all).await, notifications);
    assert_eq!((server.connections(), server.received().len()), traffic);
    assert_eq!(instance.db.count("SELECT count(*) FROM jobs").await, 0);
    assert_eq!(intent(&instance, reminder).await, cancelled);
    assert_eq!(intent(&instance, decision.id).await, decision);
    web.stop().await;
}
