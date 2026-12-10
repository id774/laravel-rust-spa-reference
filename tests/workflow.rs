// tests/workflow.rs: PostgreSQL schema, transaction, and concurrency tests.
//
// Description:
// Verifies the migrations on empty and current databases, the relational
// constraints, atomic audit and notification intent writes with rollback on
// injected database failures, and competing mutations through concurrent
// HTTP requests to the running web role.
//
// Test:
// TEST_DATABASE_URL=postgres://... cargo test --locked --test workflow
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

use serde_json::json;
use support::{Instance, Mode, Response, create_request, mutate, provision, signed_in};

const REQUESTER: &str = "requester@reference.test";
const APPROVER: &str = "approver@reference.test";
const SECOND_APPROVER: &str = "second.approver@reference.test";

fn succeeded(response: &Response, id: i64) -> bool {
    assert_eq!(response.status, 303, "{}", response.text());
    assert_eq!(response.location(), format!("/requests/{id}"));
    true
}

async fn state(instance: &Instance, id: i64) -> (String, i64) {
    let row = &instance
        .db
        .rows(&format!(
            "SELECT status, revision FROM requests WHERE id = {id}"
        ))
        .await[0];
    (row.get(0), row.get(1))
}

async fn count(instance: &Instance, sql: &str) -> i64 {
    instance.db.count(sql).await
}

#[tokio::test(flavor = "multi_thread")]
async fn migrations_run_on_empty_and_current_databases() {
    let instance = Instance::configure(
        Mode::Deployment,
        &[("REFERENCE_TRUSTED_PROXIES", "192.0.2.10")],
    )
    .await;

    let first = instance.run_ok(&["migrate", "--force"]).await;
    assert!(first.contains("9 migrations ran"), "{first}");
    let status = instance.run_ok(&["migrate:status"]).await;
    assert!(status.contains("2026_12_09_000006_create_notification_intents_table"));

    instance.provision_deployment_accounts().await;
    let owner = instance.user_id(REQUESTER).await;
    instance
        .db
        .execute(&format!(
            "INSERT INTO requests (owner_id, title, description, status, revision, created_at, updated_at)
             VALUES ({owner}, 'Kept', 'Kept', 'DRAFT', 1, now(), now())"
        ))
        .await;

    // Running the migrations on the current database keeps its data.
    let again = instance.run_ok(&["migrate", "--force"]).await;
    assert!(again.contains("No pending migrations"), "{again}");
    assert_eq!(
        count(
            &instance,
            "SELECT count(*) FROM requests WHERE title = 'Kept'"
        )
        .await,
        1
    );
    instance.run_ok(&["reference:check"]).await;

    // Indexes and constraints exist.
    for index in [
        "requests_owner_updated_index",
        "file_objects_state_cleanup_index",
        "attachments_request_index",
        "audit_records_request_index",
    ] {
        let found = count(
            &instance,
            &format!("SELECT count(*) FROM pg_indexes WHERE indexname = '{index}'"),
        )
        .await;
        assert_eq!(found, 1, "{index}");
    }
    for invalid in [
        format!(
            "INSERT INTO requests (owner_id, title, description, status, revision, created_at, updated_at)
             VALUES ({owner}, 'T', 'D', 'DRAFT', 1, now(), now() - interval '1 day')"
        ),
        format!(
            "INSERT INTO requests (owner_id, title, description, status, revision, created_at, updated_at, submitted_at)
             VALUES ({owner}, 'T', 'D', 'DRAFT', 1, now(), now(), now())"
        ),
        format!(
            "INSERT INTO requests (owner_id, title, description, status, revision, created_at, updated_at)
             VALUES ({owner}, ' ', 'D', 'DRAFT', 1, now(), now())"
        ),
        "INSERT INTO users (email, name, password, role, is_demo, created_at, updated_at)
         VALUES ('UPPER@reference.test', 'U', 'x', 'REQUESTER', false, now(), now())"
            .to_owned(),
        "INSERT INTO users (email, name, password, role, is_demo, created_at, updated_at)
         VALUES ('requester@reference.test', 'U', 'x', 'REQUESTER', false, now(), now())"
            .to_owned(),
    ] {
        let result = instance.db.client().batch_execute(&invalid).await;
        assert!(result.is_err(), "{invalid} was accepted");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn audit_and_intent_failures_roll_back_the_transition() {
    let instance = Instance::deployment("192.0.2.10").await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let id = create_request(&mut requester, "Atomic", "Atomic").await;

    // Audit records cannot be changed once written.
    assert!(
        instance
            .db
            .client()
            .batch_execute("UPDATE audit_records SET operation = 'DRAFT_UPDATED'")
            .await
            .is_err()
    );
    assert!(
        instance
            .db
            .client()
            .batch_execute("DELETE FROM audit_records")
            .await
            .is_err()
    );

    for table in ["audit_records", "notification_intents"] {
        instance
            .db
            .execute(&format!(
                "CREATE FUNCTION fail_{table}() RETURNS trigger LANGUAGE plpgsql AS $$
                 BEGIN RAISE EXCEPTION 'injected {table} failure'; END; $$;
                 CREATE TRIGGER fail_{table} BEFORE INSERT ON {table}
                     FOR EACH ROW EXECUTE FUNCTION fail_{table}();"
            ))
            .await;
        let response = mutate(
            &mut requester,
            "POST",
            &format!("/requests/{id}/submit"),
            json!({"revision": "1"}),
        )
        .await;
        response.assert_status(500);
        let page = response.page();
        assert_eq!(page["component"], "Error");
        assert!(page["props"]["correlationId"].is_string());
        assert!(!response.text().contains("injected"));
        assert_eq!(state(&instance, id).await, ("DRAFT".to_owned(), 1));
        assert_eq!(
            count(
                &instance,
                &format!("SELECT count(*) FROM audit_records WHERE request_id = {id}")
            )
            .await,
            1
        );
        assert_eq!(
            count(&instance, "SELECT count(*) FROM notification_intents").await,
            0
        );
        instance
            .db
            .execute(&format!("DROP TRIGGER fail_{table} ON {table}"))
            .await;
    }

    // Without the injected failure the same transition commits with its
    // audit record and one intent per approver.
    let response = mutate(
        &mut requester,
        "POST",
        &format!("/requests/{id}/submit"),
        json!({"revision": "1"}),
    )
    .await;
    succeeded(&response, id);
    assert_eq!(state(&instance, id).await, ("SUBMITTED".to_owned(), 2));
    assert_eq!(
        count(&instance, "SELECT count(*) FROM notification_intents WHERE kind = 'SUBMITTED' AND status = 'PENDING' AND attempt_count = 0").await,
        1
    );
    let payload = instance
        .db
        .text("SELECT payload::text FROM notification_intents")
        .await
        .unwrap();
    let payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["requestId"], id.to_string());
    assert_eq!(payload["title"], "Atomic");
    assert_eq!(payload["status"], "SUBMITTED");
    assert!(payload["reason"].is_null());
}

#[tokio::test(flavor = "multi_thread")]
async fn competing_mutations_with_one_revision_have_one_winner() {
    let instance = Instance::deployment("192.0.2.10").await;
    provision(&instance, SECOND_APPROVER, "Sam Second", "APPROVER").await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let mut other_tab = signed_in(&instance, &web, REQUESTER).await;
    let mut approver = signed_in(&instance, &web, APPROVER).await;
    let mut second = signed_in(&instance, &web, SECOND_APPROVER).await;

    for round in 0..5 {
        // Two decisions with the same revision.
        let id = create_request(&mut requester, &format!("Race {round}"), "Race").await;
        mutate(
            &mut requester,
            "POST",
            &format!("/requests/{id}/submit"),
            json!({"revision": "1"}),
        )
        .await
        .assert_status(303);
        let intents_before = count(&instance, "SELECT count(*) FROM notification_intents").await;
        let approve_path = format!("/requests/{id}/approve");
        let reject_path = format!("/requests/{id}/reject");
        let (first, other) = tokio::join!(
            mutate(
                &mut approver,
                "POST",
                &approve_path,
                json!({"revision": "2"})
            ),
            mutate(
                &mut second,
                "POST",
                &reject_path,
                json!({"revision": "2", "reason": "No"})
            ),
        );
        succeeded(&first, id);
        succeeded(&other, id);
        let (status, revision) = state(&instance, id).await;
        assert!(status == "APPROVED" || status == "REJECTED");
        assert_eq!(revision, 3);
        assert_eq!(
            count(
                &instance,
                &format!(
                    "SELECT count(*) FROM audit_records WHERE request_id = {id}
                   AND operation IN ('REQUEST_APPROVED', 'REQUEST_REJECTED')"
                )
            )
            .await,
            1
        );
        assert_eq!(
            count(&instance, "SELECT count(*) FROM notification_intents").await - intents_before,
            1,
            "one decision intent for the owner"
        );

        // A draft edit and a submission with the same revision.
        let id = create_request(&mut requester, &format!("Edit race {round}"), "Race").await;
        let update_path = format!("/requests/{id}");
        let submit_path = format!("/requests/{id}/submit");
        let (edit, submit) = tokio::join!(
            mutate(
                &mut requester,
                "PATCH",
                &update_path,
                json!({"title": "Edited", "description": "Edited", "revision": "1"})
            ),
            mutate(
                &mut other_tab,
                "POST",
                &submit_path,
                json!({"revision": "1"})
            ),
        );
        succeeded(&edit, id);
        succeeded(&submit, id);
        let (status, revision) = state(&instance, id).await;
        assert_eq!(revision, 2, "exactly one mutation succeeded");
        let audits = count(
            &instance,
            &format!("SELECT count(*) FROM audit_records WHERE request_id = {id}"),
        )
        .await;
        assert_eq!(audits, 2);
        let submitted_intents = count(
            &instance,
            &format!("SELECT count(*) FROM notification_intents WHERE request_id = {id}"),
        )
        .await;
        if status == "SUBMITTED" {
            assert_eq!(submitted_intents, 2, "one intent per approver");
        } else {
            assert_eq!(status, "DRAFT");
            assert_eq!(submitted_intents, 0);
        }
    }
}
