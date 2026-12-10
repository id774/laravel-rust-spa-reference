// tests/browser_contract.rs: Browser-facing route and page contract tests.
//
// Description:
// Exercises every browser route through the running web role with real
// sessions and PostgreSQL: initial documents and Inertia responses, page
// properties, mutations and redirects, access and failure precedence, field
// validation, conflict feedback, search, filters, pagination, the read-only
// administrator, and the health route.
//
// Test:
// TEST_DATABASE_URL=postgres://... cargo test --locked --test browser_contract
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

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Value, json};
use support::{
    Body, Directory, Instance, PASSWORD, Response, create_request, detail, eventually, feedback,
    form, mutate, provision, signed_in,
};

const REQUESTER: &str = "requester@reference.test";
const APPROVER: &str = "approver@reference.test";
const ADMINISTRATOR: &str = "administrator@reference.test";
const OTHER: &str = "other.requester@reference.test";

async fn deployment() -> Instance {
    let instance = Instance::deployment("192.0.2.10").await;
    provision(&instance, OTHER, "Owen Other", "REQUESTER").await;
    instance
}

fn conflict(value: &Value, id: i64) {
    assert_eq!(value["kind"], "conflict", "{value}");
    assert_eq!(value["reloadUrl"], format!("/requests/{id}"));
}

async fn writes(instance: &Instance) -> (i64, i64, i64) {
    (
        instance
            .db
            .count("SELECT coalesce(sum(revision), 0)::bigint FROM requests")
            .await,
        instance
            .db
            .count("SELECT count(*) FROM audit_records")
            .await,
        instance
            .db
            .count("SELECT count(*) FROM notification_intents")
            .await,
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn the_request_workflow_follows_the_route_contract() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;

    // Create page, creation, and one-time success feedback.
    let page = requester
        .visit("GET", "/requests/create", Body::Empty)
        .await;
    page.assert_status(200);
    assert_eq!(page.page()["component"], "Requests/Create");
    let id = create_request(&mut requester, "  Laptop  ", "  A new laptop  ").await;
    let shown = detail(&mut requester, id).await;
    assert_eq!(shown["flash"]["feedback"]["kind"], "success");
    assert!(shown["flash"]["feedback"]["reloadUrl"].is_null());
    let request = &shown["props"]["request"];
    assert_eq!(request["id"], id.to_string());
    assert_eq!(request["title"], "Laptop");
    assert_eq!(request["description"], "A new laptop");
    assert_eq!(request["status"], "DRAFT");
    assert_eq!(request["revision"], "1");
    assert!(request["submittedAt"].is_null());
    assert!(request["decidedAt"].is_null());
    assert!(request["decision"].is_null());
    assert_eq!(request["attachments"], json!([]));
    assert!(request["owner"]["id"].is_string());
    assert!(request["owner"].get("email").is_none());
    let created_at = request["createdAt"].as_str().unwrap();
    assert!(created_at.ends_with('Z') && created_at.contains('T'));
    assert_eq!(
        shown["props"]["actions"],
        json!({"edit": true, "submit": true, "addAttachment": true,
               "removeAttachment": true, "approve": false, "reject": false})
    );
    // Feedback is displayed only once.
    assert!(detail(&mut requester, id).await["flash"]["feedback"].is_null());

    // The direct document and the Inertia response carry the same page.
    let direct = requester.get(&format!("/requests/{id}")).await;
    direct.assert_status(200);
    assert!(direct.text().starts_with("<!DOCTYPE html>"));
    let inertia = requester
        .visit("GET", &format!("/requests/{id}"), Body::Empty)
        .await;
    assert_eq!(direct.page()["props"], inertia.page()["props"]);
    assert_eq!(direct.page()["component"], inertia.page()["component"]);

    // Edit and update.
    let edit = requester
        .visit("GET", &format!("/requests/{id}/edit"), Body::Empty)
        .await;
    edit.assert_status(200);
    assert_eq!(edit.page()["component"], "Requests/Edit");
    assert_eq!(edit.page()["props"]["request"]["id"], id.to_string());
    let response = mutate(
        &mut requester,
        "PATCH",
        &format!("/requests/{id}"),
        json!({"title": "Laptop 2", "description": "Updated", "revision": "1",
               "status": "APPROVED", "owner_id": "999"}),
    )
    .await;
    response.assert_status(303);
    assert_eq!(response.location(), format!("/requests/{id}"));
    let shown = detail(&mut requester, id).await;
    assert_eq!(shown["props"]["request"]["title"], "Laptop 2");
    assert_eq!(shown["props"]["request"]["status"], "DRAFT");
    assert_eq!(shown["props"]["request"]["revision"], "2");

    // Submit.
    let response = mutate(
        &mut requester,
        "POST",
        &format!("/requests/{id}/submit"),
        json!({"revision": "2"}),
    )
    .await;
    response.assert_status(303);
    let shown = detail(&mut requester, id).await;
    assert_eq!(shown["props"]["request"]["status"], "SUBMITTED");
    assert!(shown["props"]["request"]["submittedAt"].is_string());
    assert_eq!(shown["props"]["actions"]["edit"], false);
    assert_eq!(shown["props"]["actions"]["submit"], false);

    // The approver sees it in the queue and approves it.
    let mut approver = signed_in(&instance, &web, APPROVER).await;
    let queue = approver.visit("GET", "/approvals", Body::Empty).await;
    queue.assert_status(200);
    let queue = queue.page();
    assert_eq!(queue["component"], "Approvals/Index");
    assert_eq!(
        queue["props"]["filters"],
        json!({"q": "", "status": "SUBMITTED"})
    );
    assert_eq!(queue["props"]["requests"][0]["id"], id.to_string());
    let shown = detail(&mut approver, id).await;
    assert_eq!(shown["props"]["actions"]["approve"], true);
    assert_eq!(shown["props"]["actions"]["reject"], true);
    let response = mutate(
        &mut approver,
        "POST",
        &format!("/requests/{id}/approve"),
        json!({"revision": "3"}),
    )
    .await;
    response.assert_status(303);
    let shown = detail(&mut approver, id).await;
    assert_eq!(shown["props"]["request"]["status"], "APPROVED");
    let decision = &shown["props"]["request"]["decision"];
    assert_eq!(decision["actor"]["name"], "Alan Approver");
    assert!(decision["reason"].is_null());
    assert!(decision["decidedAt"].is_string());

    // A second request is rejected with a required reason.
    let other = create_request(&mut requester, "Desk", "A desk").await;
    mutate(
        &mut requester,
        "POST",
        &format!("/requests/{other}/submit"),
        json!({"revision": "1"}),
    )
    .await
    .assert_status(303);
    let before = writes(&instance).await;
    let response = mutate(
        &mut approver,
        "POST",
        &format!("/requests/{other}/reject"),
        json!({"revision": "2", "reason": "   "}),
    )
    .await;
    response.assert_status(303);
    assert_eq!(response.location(), format!("/requests/{other}"));
    let shown = detail(&mut approver, other).await;
    assert!(shown["props"]["errors"]["reason"].is_string());
    assert_eq!(writes(&instance).await, before, "no write on invalid input");
    mutate(
        &mut approver,
        "POST",
        &format!("/requests/{other}/reject"),
        json!({"revision": "2", "reason": "Over budget"}),
    )
    .await
    .assert_status(303);
    let shown = detail(&mut approver, other).await;
    assert_eq!(shown["props"]["request"]["status"], "REJECTED");
    assert_eq!(
        shown["props"]["request"]["decision"]["reason"],
        "Over budget"
    );

    // Revisions advanced once for each successful mutation, with one audit
    // record each.
    assert_eq!(
        instance
            .db
            .count(&format!(
                "SELECT count(*) FROM audit_records WHERE request_id = {id}"
            ))
            .await,
        4
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn failures_follow_the_specified_precedence() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let mut other = signed_in(&instance, &web, OTHER).await;
    let mut approver = signed_in(&instance, &web, APPROVER).await;
    let mut administrator = signed_in(&instance, &web, ADMINISTRATOR).await;

    let id = create_request(&mut requester, "Owned", "Owned draft").await;
    let before = writes(&instance).await;

    // A caller with an unauthorized role receives HTTP 403 even when the
    // request does not exist, without revealing whether it exists.
    for (who, method, path) in [
        (APPROVER, "POST", "/requests/999999/submit".to_owned()),
        (APPROVER, "PATCH", "/requests/999999".to_owned()),
        (REQUESTER, "POST", "/requests/999999/approve".to_owned()),
        (ADMINISTRATOR, "POST", "/requests".to_owned()),
        (ADMINISTRATOR, "POST", format!("/requests/{id}/reject")),
    ] {
        let client = match who {
            APPROVER => &mut approver,
            REQUESTER => &mut requester,
            _ => &mut administrator,
        };
        let response = mutate(
            client,
            method,
            &path,
            json!({"revision": "1", "reason": "x",
                                                          "title": "t", "description": "d"}),
        )
        .await;
        response.assert_status(403);
        assert_eq!(response.page()["component"], "Error");
        assert_eq!(response.page()["props"]["status"], 403);
    }
    for (who, path) in [
        (REQUESTER, "/approvals"),
        (REQUESTER, "/admin/audit"),
        (APPROVER, "/requests/create"),
        (ADMINISTRATOR, "/approvals"),
    ] {
        let client = match who {
            APPROVER => &mut approver,
            REQUESTER => &mut requester,
            _ => &mut administrator,
        };
        client
            .visit("GET", path, Body::Empty)
            .await
            .assert_status(403);
    }

    // A caller with the required role receives HTTP 404 when the identifier is
    // malformed or out of range.
    for path in [
        "/requests/abc",
        "/requests/0",
        "/requests/-1",
        "/requests/01x",
        "/requests/9223372036854775808",
        "/requests/999999",
    ] {
        let response = requester.visit("GET", path, Body::Empty).await;
        response.assert_status(404);
        assert_eq!(response.page()["component"], "Error");
    }
    mutate(
        &mut requester,
        "POST",
        "/requests/abc/submit",
        json!({"revision": "1"}),
    )
    .await
    .assert_status(404);

    // A requester attempting to access another requester's record receives HTTP
    // 404, even when the submitted form input is invalid.
    let response = mutate(
        &mut other,
        "PATCH",
        &format!("/requests/{id}"),
        json!({"title": "", "description": "", "revision": "x"}),
    )
    .await;
    response.assert_status(404);
    assert!(
        response.page()["props"]["errors"]
            .as_object()
            .is_none_or(|errors| errors.is_empty())
    );
    other
        .visit("GET", &format!("/requests/{id}"), Body::Empty)
        .await
        .assert_status(404);
    other
        .visit("GET", &format!("/requests/{id}/edit"), Body::Empty)
        .await
        .assert_status(404);
    // Approvers never read drafts.
    approver
        .visit("GET", &format!("/requests/{id}"), Body::Empty)
        .await
        .assert_status(404);
    assert_eq!(writes(&instance).await, before);

    // Invalid input with a valid revision returns to the form with errors.
    let response = mutate(
        &mut requester,
        "PATCH",
        &format!("/requests/{id}"),
        json!({"title": " ", "description": "x".repeat(4001), "revision": "1"}),
    )
    .await;
    response.assert_status(303);
    assert_eq!(response.location(), format!("/requests/{id}/edit"));
    let edit = requester
        .visit("GET", &format!("/requests/{id}/edit"), Body::Empty)
        .await
        .page();
    assert!(edit["props"]["errors"]["title"].is_string());
    assert!(edit["props"]["errors"]["description"].is_string());
    assert_eq!(writes(&instance).await, before);

    // Duplicate scalar fields are rejected.
    let response = requester
        .send(
            "PATCH",
            &format!("/requests/{id}"),
            &[],
            form(&[
                ("title", "A"),
                ("title", "B"),
                ("description", "D"),
                ("revision", "1"),
            ]),
        )
        .await;
    response.assert_status(303);
    assert_eq!(writes(&instance).await, before);

    // A stale revision results in a conflict response without changing the
    // record.
    let response = mutate(
        &mut requester,
        "PATCH",
        &format!("/requests/{id}"),
        json!({"title": "New", "description": "New", "revision": "7"}),
    )
    .await;
    response.assert_status(303);
    assert_eq!(response.location(), format!("/requests/{id}"));
    conflict(
        &feedback(&mut requester, &format!("/requests/{id}")).await,
        id,
    );
    assert_eq!(writes(&instance).await, before);

    // After submission, a matching revision in a disallowed state and a
    // stale revision are both conflicts.
    mutate(
        &mut requester,
        "POST",
        &format!("/requests/{id}/submit"),
        json!({"revision": "1"}),
    )
    .await
    .assert_status(303);
    let before = writes(&instance).await;
    for revision in ["2", "1"] {
        let response = mutate(
            &mut requester,
            "POST",
            &format!("/requests/{id}/submit"),
            json!({"revision": revision}),
        )
        .await;
        response.assert_status(303);
        assert_eq!(response.location(), format!("/requests/{id}"));
        let value = feedback(&mut requester, &format!("/requests/{id}")).await;
        conflict(&value, id);
    }
    assert_eq!(writes(&instance).await, before);

    // A direct edit of a submitted request redirects with conflict feedback.
    let response = requester.get(&format!("/requests/{id}/edit")).await;
    response.assert_status(302);
    assert_eq!(response.location(), format!("/requests/{id}"));
    conflict(
        &feedback(&mut requester, &format!("/requests/{id}")).await,
        id,
    );

    // The owner cannot approve or reject the request. The administrator has
    // read-only access and cannot perform actions that change the request.
    mutate(
        &mut requester,
        "POST",
        &format!("/requests/{id}/approve"),
        json!({"revision": "2"}),
    )
    .await
    .assert_status(403);
    let shown = detail(&mut administrator, id).await;
    assert_eq!(
        shown["props"]["actions"],
        json!({"edit": false, "submit": false, "addAttachment": false,
               "removeAttachment": false, "approve": false, "reject": false})
    );
    for (method, path) in [
        ("POST", format!("/requests/{id}/approve")),
        ("PATCH", format!("/requests/{id}")),
        ("POST", format!("/requests/{id}/submit")),
    ] {
        mutate(&mut administrator, method, &path, json!({"revision": "2"}))
            .await
            .assert_status(403);
    }
    assert_eq!(writes(&instance).await, before);

    // Unsupported methods and paths.
    requester
        .send("PUT", "/requests", &[], Body::Empty)
        .await
        .assert_status(405);
    requester
        .send("DELETE", &format!("/requests/{id}"), &[], Body::Empty)
        .await
        .assert_status(405);
    requester
        .visit("GET", "/api/requests", Body::Empty)
        .await
        .assert_status(404);
}

#[tokio::test(flavor = "multi_thread")]
async fn lists_search_filter_and_paginate_the_authorized_collection() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let mut other = signed_in(&instance, &web, OTHER).await;
    let mut approver = signed_in(&instance, &web, APPROVER).await;
    let mut administrator = signed_in(&instance, &web, ADMINISTRATOR).await;

    let mut ids = Vec::new();
    for index in 0..22 {
        let title = match index {
            0 => "100% complete".to_owned(),
            1 => "snake_case item".to_owned(),
            _ => format!("Item {index:02}"),
        };
        ids.push(create_request(&mut requester, &title, "Body").await);
    }
    create_request(&mut other, "Other owner", "Body").await;
    for id in &ids[..3] {
        mutate(
            &mut requester,
            "POST",
            &format!("/requests/{id}/submit"),
            json!({"revision": "1"}),
        )
        .await
        .assert_status(303);
    }

    // The owner sees only their own requests, newest change first.
    let page = requester
        .visit("GET", "/requests", Body::Empty)
        .await
        .page();
    assert_eq!(page["component"], "Requests/Index");
    assert_eq!(
        page["props"]["pagination"],
        json!({"page": 1, "perPage": 20, "total": 22, "lastPage": 2})
    );
    assert_eq!(page["props"]["canCreate"], true);
    assert_eq!(page["props"]["filters"], json!({"q": "", "status": null}));
    let listed: Vec<&str> = page["props"]["requests"]
        .as_array()
        .unwrap()
        .iter()
        .map(|request| request["id"].as_str().unwrap())
        .collect();
    assert_eq!(listed.len(), 20);
    assert_eq!(
        listed[0],
        ids[2].to_string(),
        "the latest update comes first"
    );
    assert!(
        !page["props"]["requests"]
            .to_string()
            .contains("Other owner")
    );
    let second = requester
        .visit("GET", "/requests?page=2", Body::Empty)
        .await
        .page();
    assert_eq!(second["props"]["requests"].as_array().unwrap().len(), 2);

    // Wildcards in the title filter are literal.
    let found = requester
        .visit("GET", "/requests?q=%25", Body::Empty)
        .await
        .page();
    assert_eq!(found["props"]["pagination"]["total"], 1);
    assert_eq!(found["props"]["requests"][0]["title"], "100% complete");
    let found = requester
        .visit("GET", "/requests?q=_case", Body::Empty)
        .await
        .page();
    assert_eq!(found["props"]["pagination"]["total"], 1);
    let found = requester
        .visit("GET", "/requests?q=ITEM&status=SUBMITTED", Body::Empty)
        .await
        .page();
    assert_eq!(found["props"]["pagination"]["total"], 2);
    assert_eq!(
        found["props"]["filters"],
        json!({"q": "ITEM", "status": "SUBMITTED"})
    );

    // Empty results and a page beyond the last page.
    let empty = requester
        .visit("GET", "/requests?q=nothing+matches", Body::Empty)
        .await
        .page();
    assert_eq!(empty["props"]["requests"], json!([]));
    assert_eq!(
        empty["props"]["pagination"],
        json!({"page": 1, "perPage": 20, "total": 0, "lastPage": 1})
    );
    let response = requester
        .visit("GET", "/requests?q=Item&status=DRAFT&page=9", Body::Empty)
        .await;
    assert!(response.status == 302 || response.status == 303);
    let location = response.location().to_owned();
    assert!(location.starts_with("/requests?"));
    assert!(location.contains("q=Item") && location.contains("status=DRAFT"));
    assert!(location.contains("page=") || location.ends_with("DRAFT"));

    // Invalid queries are rejected rather than broadened.
    for path in [
        "/requests?page=0",
        "/requests?page=abc",
        "/requests?status=UNKNOWN",
        "/requests?status=DRAFT&status=SUBMITTED",
        &format!("/requests?q={}", "x".repeat(121)),
    ] {
        let response = requester.visit("GET", path, Body::Empty).await;
        response.assert_status(400);
        assert_eq!(response.page()["props"]["status"], 400);
    }

    // The approver's list never includes drafts. The queue is ordered by
    // submission.
    let approver_list = approver.visit("GET", "/requests", Body::Empty).await.page();
    assert_eq!(approver_list["props"]["pagination"]["total"], 3);
    assert_eq!(approver_list["props"]["canCreate"], false);
    approver
        .visit("GET", "/requests?status=DRAFT", Body::Empty)
        .await
        .assert_status(200);
    let queue = approver
        .visit("GET", "/approvals", Body::Empty)
        .await
        .page();
    let queued: Vec<&str> = queue["props"]["requests"]
        .as_array()
        .unwrap()
        .iter()
        .map(|request| request["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        queued,
        vec![ids[0].to_string(), ids[1].to_string(), ids[2].to_string()]
    );
    let queue = approver
        .visit("GET", "/approvals?q=snake", Body::Empty)
        .await
        .page();
    assert_eq!(queue["props"]["pagination"]["total"], 1);
    approver
        .visit("GET", "/approvals?page=x", Body::Empty)
        .await
        .assert_status(400);

    // The administrator reads every request and the audit history.
    let all = administrator
        .visit("GET", "/requests", Body::Empty)
        .await
        .page();
    assert_eq!(all["props"]["pagination"]["total"], 23);
    let audit = administrator
        .visit("GET", "/admin/audit", Body::Empty)
        .await;
    audit.assert_status(200);
    let audit = audit.page();
    assert_eq!(audit["component"], "Admin/Audit");
    assert!(audit["props"]["requestId"].is_null());
    assert_eq!(audit["props"]["pagination"]["total"], 26);
    let entry = &audit["props"]["entries"][0];
    for field in ["id", "requestId", "operation", "occurredAt", "revision"] {
        assert!(entry[field].is_string(), "{field}");
    }
    assert!(entry["actor"]["name"].is_string());
    assert!(entry["changes"].is_object());
    let filtered = administrator
        .visit(
            "GET",
            &format!("/admin/audit?requestId={}", ids[0]),
            Body::Empty,
        )
        .await
        .page();
    assert_eq!(filtered["props"]["requestId"], ids[0].to_string());
    let operations: Vec<&str> = filtered["props"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["operation"].as_str().unwrap())
        .collect();
    assert_eq!(operations, vec!["REQUEST_SUBMITTED", "REQUEST_CREATED"]);
    assert_eq!(filtered["props"]["entries"][0]["fromStatus"], "DRAFT");
    assert_eq!(filtered["props"]["entries"][0]["toStatus"], "SUBMITTED");
    for path in [
        "/admin/audit?requestId=999999",
        "/admin/audit?requestId=x",
        "/admin/audit?page=0",
    ] {
        administrator
            .visit("GET", path, Body::Empty)
            .await
            .assert_status(400);
    }

    // An explicitly empty request filter is invalid rather than omitted.
    let before = business_records(&instance).await;
    let response = administrator
        .visit("GET", "/admin/audit?requestId=", Body::Empty)
        .await;
    response.assert_status(400);
    let page = response.page();
    assert_eq!(page["component"], "Error");
    assert_eq!(page["props"]["status"], 400);
    assert!(page["props"].get("entries").is_none(), "{page}");
    assert_eq!(business_records(&instance).await, before);
}

/// The rows of the requests, audit records, and notification intents, in a
/// form that compares both their contents and their number.
async fn business_records(instance: &Instance) -> String {
    instance
        .db
        .text(
            "SELECT json_build_array(
                 (SELECT coalesce(json_agg(r ORDER BY r.id), '[]') FROM requests r),
                 (SELECT coalesce(json_agg(a ORDER BY a.id), '[]') FROM audit_records a),
                 (SELECT coalesce(json_agg(n ORDER BY n.id), '[]') FROM notification_intents n)
             )::text",
        )
        .await
        .unwrap()
}

/// The advisory lock key that holds list reads in the snapshot test.
const SNAPSHOT_GATE: i64 = 720_261_210;

/// Run a list GET while a test-only view holds its count query, commit a
/// collection change during the wait, and return the held response.
async fn read_across_a_change(
    instance: &Instance,
    client: &mut support::HttpClient,
    table: &str,
    path: &str,
    change: &str,
) -> Response {
    instance
        .db
        .execute(&format!(
            "ALTER TABLE {table} RENAME TO snapshot_source;
             CREATE FUNCTION snapshot_test_gate() RETURNS boolean
                 LANGUAGE plpgsql VOLATILE AS $$
             BEGIN
                 PERFORM pg_advisory_xact_lock({SNAPSHOT_GATE});
                 RETURN true;
             END;
             $$;
             CREATE VIEW {table} AS SELECT * FROM snapshot_source WHERE snapshot_test_gate();"
        ))
        .await;
    let holder = instance.db.connection().await;
    holder
        .batch_execute(&format!("SELECT pg_advisory_lock({SNAPSHOT_GATE})"))
        .await
        .unwrap();

    let (response, ()) = tokio::join!(client.visit("GET", path, Body::Empty), async {
        let waiting = eventually(Duration::from_secs(10), || async {
            instance
                .db
                .count(&format!(
                    "SELECT count(*) FROM pg_locks l
                     JOIN pg_stat_activity a ON a.pid = l.pid
                     WHERE l.locktype = 'advisory' AND NOT l.granted
                       AND l.objid = {SNAPSHOT_GATE}
                       AND a.wait_event_type = 'Lock'
                       AND a.query ILIKE 'SELECT count(*)%'"
                ))
                .await
                == 1
        })
        .await;
        // Commit the change and release the gate even when the wait failed,
        // so that the held request finishes.
        holder.batch_execute(change).await.unwrap();
        holder
            .batch_execute(&format!("SELECT pg_advisory_unlock({SNAPSHOT_GATE})"))
            .await
            .unwrap();
        assert!(waiting, "the count query did not wait at the gate");
    });
    drop(holder);
    instance
        .db
        .execute(&format!(
            "DROP VIEW {table};
             DROP FUNCTION snapshot_test_gate();
             ALTER TABLE snapshot_source RENAME TO {table};"
        ))
        .await;
    response
}

/// The IDs and one string field of the listed records.
fn listed(page: &Value, list: &str, field: &str) -> Vec<(String, String)> {
    page["props"][list]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["id"].as_str().unwrap().to_owned(),
                item[field].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn list_totals_and_rows_use_one_snapshot() {
    let one = json!({"page": 1, "perPage": 20, "total": 1, "lastPage": 1});
    let none = json!({"page": 1, "perPage": 20, "total": 0, "lastPage": 1});

    // The request list keeps the title it counted.
    {
        let instance = deployment().await;
        let web = instance.web().await;
        let mut requester = signed_in(&instance, &web, REQUESTER).await;
        let id = create_request(&mut requester, "Snapshot original", "Body").await;
        let before = business_records(&instance).await;
        let response = read_across_a_change(
            &instance,
            &mut requester,
            "requests",
            "/requests?q=Snapshot",
            &format!(
                "UPDATE snapshot_source
                 SET title = 'Changed title', revision = revision + 1,
                     updated_at = statement_timestamp()
                 WHERE id = {id}"
            ),
        )
        .await;
        response.assert_status(200);
        let page = response.page();
        assert_eq!(page["props"]["pagination"], one, "{page}");
        assert_eq!(
            listed(&page, "requests", "title"),
            vec![(id.to_string(), "Snapshot original".to_owned())]
        );
        let changed = business_records(&instance).await;
        assert_ne!(changed, before);
        let page = requester
            .visit("GET", "/requests?q=Snapshot", Body::Empty)
            .await
            .page();
        assert_eq!(page["props"]["pagination"], none, "{page}");
        assert_eq!(page["props"]["requests"], json!([]));
        assert_eq!(business_records(&instance).await, changed);
        web.stop().await;
    }

    // The approval queue keeps the submitted request it counted.
    {
        let instance = deployment().await;
        let web = instance.web().await;
        let mut requester = signed_in(&instance, &web, REQUESTER).await;
        let mut approver = signed_in(&instance, &web, APPROVER).await;
        let approver_id = instance.user_id(APPROVER).await;
        let id = create_request(&mut requester, "Snapshot queued", "Body").await;
        mutate(
            &mut requester,
            "POST",
            &format!("/requests/{id}/submit"),
            json!({"revision": "1"}),
        )
        .await
        .assert_status(303);
        let response = read_across_a_change(
            &instance,
            &mut approver,
            "requests",
            "/approvals?q=Snapshot",
            &format!(
                "UPDATE snapshot_source
                 SET status = 'APPROVED', decided_by = {approver_id},
                     decided_at = statement_timestamp(), updated_at = statement_timestamp(),
                     revision = revision + 1
                 WHERE id = {id}"
            ),
        )
        .await;
        response.assert_status(200);
        let page = response.page();
        assert_eq!(page["props"]["pagination"], one, "{page}");
        assert_eq!(
            listed(&page, "requests", "status"),
            vec![(id.to_string(), "SUBMITTED".to_owned())]
        );
        let changed = business_records(&instance).await;
        let page = approver
            .visit("GET", "/approvals?q=Snapshot", Body::Empty)
            .await
            .page();
        assert_eq!(page["props"]["pagination"], none, "{page}");
        assert_eq!(page["props"]["requests"], json!([]));
        assert_eq!(business_records(&instance).await, changed);
        web.stop().await;
    }

    // The audit list keeps the history it counted.
    {
        let instance = deployment().await;
        let web = instance.web().await;
        let mut requester = signed_in(&instance, &web, REQUESTER).await;
        let mut administrator = signed_in(&instance, &web, ADMINISTRATOR).await;
        let owner = instance.user_id(REQUESTER).await;
        let id = create_request(&mut requester, "Snapshot audited", "Body").await;
        let path = format!("/admin/audit?requestId={id}");
        let response = read_across_a_change(
            &instance,
            &mut administrator,
            "audit_records",
            &path,
            &format!(
                "UPDATE requests
                 SET title = 'Snapshot audited again', revision = 2,
                     updated_at = statement_timestamp()
                 WHERE id = {id};
                 INSERT INTO snapshot_source
                     (request_id, actor_id, operation, occurred_at, revision,
                      from_status, to_status, changes)
                 VALUES ({id}, {owner}, 'DRAFT_UPDATED', statement_timestamp(), 2,
                         'DRAFT', 'DRAFT',
                         jsonb_build_object(
                             'before', jsonb_build_object(
                                 'title', 'Snapshot audited', 'description', 'Body'),
                             'after', jsonb_build_object(
                                 'title', 'Snapshot audited again', 'description', 'Body')))"
            ),
        )
        .await;
        response.assert_status(200);
        let page = response.page();
        assert_eq!(page["props"]["pagination"], one, "{page}");
        assert_eq!(
            listed(&page, "entries", "revision")
                .into_iter()
                .map(|(_, revision)| revision)
                .collect::<Vec<_>>(),
            vec!["1"]
        );
        let changed = business_records(&instance).await;
        let page = administrator.visit("GET", &path, Body::Empty).await.page();
        assert_eq!(
            page["props"]["pagination"],
            json!({"page": 1, "perPage": 20, "total": 2, "lastPage": 1}),
            "{page}"
        );
        assert_eq!(
            listed(&page, "entries", "revision")
                .into_iter()
                .map(|(_, revision)| revision)
                .collect::<Vec<_>>(),
            vec!["2", "1"]
        );
        assert_eq!(business_records(&instance).await, changed);
        web.stop().await;
    }

    // Empty collections, page sizes, order, and pages beyond the last one.
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let mut approver = signed_in(&instance, &web, APPROVER).await;
    let mut administrator = signed_in(&instance, &web, ADMINISTRATOR).await;
    const MAX: &str = "9223372036854775807";
    let redirect = |response: Response, location: &str| {
        response.assert_status(302);
        assert_eq!(response.location(), location);
    };
    for (client, path, list) in [
        (&mut requester, "/requests", "requests"),
        (&mut approver, "/approvals", "requests"),
        (&mut administrator, "/admin/audit", "entries"),
    ] {
        let page = client.visit("GET", path, Body::Empty).await.page();
        assert_eq!(page["props"]["pagination"], none, "{page}");
        assert_eq!(page["props"][list], json!([]));
    }
    redirect(
        requester
            .visit("GET", &format!("/requests?q=Item&page={MAX}"), Body::Empty)
            .await,
        "/requests?q=Item",
    );
    redirect(
        approver
            .visit("GET", &format!("/approvals?q=Item&page={MAX}"), Body::Empty)
            .await,
        "/approvals?q=Item",
    );
    redirect(
        administrator
            .visit("GET", &format!("/admin/audit?page={MAX}"), Body::Empty)
            .await,
        "/admin/audit",
    );

    let mut ids = Vec::new();
    for index in 0..21 {
        let id = create_request(&mut requester, &format!("Item {index:02}"), "Body").await;
        mutate(
            &mut requester,
            "POST",
            &format!("/requests/{id}/submit"),
            json!({"revision": "1"}),
        )
        .await
        .assert_status(303);
        ids.push(id.to_string());
    }
    let newest_first: Vec<String> = ids.iter().rev().cloned().collect();

    let page = requester
        .visit("GET", "/requests?q=Item&status=SUBMITTED", Body::Empty)
        .await
        .page();
    assert_eq!(
        page["props"]["pagination"],
        json!({"page": 1, "perPage": 20, "total": 21, "lastPage": 2})
    );
    let order: Vec<String> = listed(&page, "requests", "id")
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(order, newest_first[..20]);
    redirect(
        requester
            .visit(
                "GET",
                &format!("/requests?q=Item&status=SUBMITTED&page={MAX}"),
                Body::Empty,
            )
            .await,
        "/requests?q=Item&status=SUBMITTED&page=2",
    );

    let page = approver
        .visit("GET", "/approvals?q=Item", Body::Empty)
        .await
        .page();
    assert_eq!(
        page["props"]["pagination"],
        json!({"page": 1, "perPage": 20, "total": 21, "lastPage": 2})
    );
    let order: Vec<String> = listed(&page, "requests", "id")
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(order, ids[..20]);
    let page = approver
        .visit("GET", "/approvals?q=Item&page=2", Body::Empty)
        .await
        .page();
    assert_eq!(listed(&page, "requests", "id").len(), 1);
    redirect(
        approver
            .visit("GET", &format!("/approvals?q=Item&page={MAX}"), Body::Empty)
            .await,
        "/approvals?q=Item&page=2",
    );

    let page = administrator
        .visit("GET", "/admin/audit", Body::Empty)
        .await
        .page();
    assert_eq!(
        page["props"]["pagination"],
        json!({"page": 1, "perPage": 20, "total": 42, "lastPage": 3})
    );
    let entries = page["props"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 20);
    let order: Vec<(String, i64)> = entries
        .iter()
        .map(|entry| {
            (
                entry["occurredAt"].as_str().unwrap().to_owned(),
                entry["id"].as_str().unwrap().parse().unwrap(),
            )
        })
        .collect();
    let mut sorted = order.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(order, sorted, "newest audit records first");
    redirect(
        administrator
            .visit("GET", &format!("/admin/audit?page={MAX}"), Body::Empty)
            .await,
        "/admin/audit?page=3",
    );
    let first = &ids[0];
    redirect(
        administrator
            .visit(
                "GET",
                &format!("/admin/audit?requestId={first}&page={MAX}"),
                Body::Empty,
            )
            .await,
        &format!("/admin/audit?requestId={first}"),
    );
    administrator
        .visit("GET", "/admin/audit?requestId=", Body::Empty)
        .await
        .assert_status(400);
    for client in [&mut requester, &mut approver] {
        client
            .visit("GET", "/admin/audit", Body::Empty)
            .await
            .assert_status(403);
    }
    web.stop().await;
}

/// A string of supplementary plane characters, each of which is one Unicode
/// scalar value and two UTF-16 code units, with surrounding spaces.
fn wide(count: usize) -> String {
    format!("  {}  ", "\u{20BB7}".repeat(count))
}

fn query(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn unicode_text_limits_apply_after_trimming() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let mut approver = signed_in(&instance, &web, APPROVER).await;

    // Creation accepts the limits after trimming and rejects one more.
    let id = create_request(&mut requester, &wide(120), &wide(4000)).await;
    let request = &detail(&mut requester, id).await["props"]["request"];
    assert_eq!(request["title"], wide(120).trim());
    assert_eq!(request["description"], wide(4000).trim());
    let before = business_records(&instance).await;
    for (title, description, field) in [
        (wide(121), wide(4000), "title"),
        (wide(120), wide(4001), "description"),
    ] {
        let response = mutate(
            &mut requester,
            "POST",
            "/requests",
            json!({"title": title, "description": description}),
        )
        .await;
        response.assert_status(303);
        assert_eq!(response.location(), "/requests/create");
        let errors = requester
            .visit("GET", "/requests/create", Body::Empty)
            .await
            .page()["props"]["errors"]
            .clone();
        assert!(errors[field].is_string(), "{field}: {errors}");
        assert_eq!(errors.as_object().unwrap().len(), 1, "{errors}");
        assert_eq!(business_records(&instance).await, before);
    }

    // Editing follows the same limits.
    for (title, description, field) in [
        (wide(121), wide(4000), "title"),
        (wide(120), wide(4001), "description"),
    ] {
        let response = mutate(
            &mut requester,
            "PATCH",
            &format!("/requests/{id}"),
            json!({"title": title, "description": description, "revision": "1"}),
        )
        .await;
        response.assert_status(303);
        assert_eq!(response.location(), format!("/requests/{id}/edit"));
        let errors = requester
            .visit("GET", &format!("/requests/{id}/edit"), Body::Empty)
            .await
            .page()["props"]["errors"]
            .clone();
        assert!(errors[field].is_string(), "{field}: {errors}");
        assert_eq!(errors.as_object().unwrap().len(), 1, "{errors}");
        assert_eq!(business_records(&instance).await, before);
    }
    let title = format!("{}x", wide(119).trim());
    mutate(
        &mut requester,
        "PATCH",
        &format!("/requests/{id}"),
        json!({"title": format!(" {title} "), "description": wide(4000), "revision": "1"}),
    )
    .await
    .assert_status(303);
    let request = &detail(&mut requester, id).await["props"]["request"];
    assert_eq!(request["title"], title);
    assert_eq!(request["description"], wide(4000).trim());
    assert_eq!(request["revision"], "2");
    mutate(
        &mut requester,
        "POST",
        &format!("/requests/{id}/submit"),
        json!({"revision": "2"}),
    )
    .await
    .assert_status(303);

    // The title filter accepts 120 values after trimming on both lists and
    // rejects 121 values with HTTP 400.
    let filter = format!("  {}  ", wide(119).trim());
    for (client, path) in [(&mut requester, "/requests"), (&mut approver, "/approvals")] {
        let found = client
            .visit("GET", &format!("{path}?q={}", query(&filter)), Body::Empty)
            .await;
        found.assert_status(200);
        let found = found.page();
        assert_eq!(found["props"]["filters"]["q"], filter.trim());
        assert_eq!(found["props"]["pagination"]["total"], 1, "{path}");
        assert_eq!(found["props"]["requests"][0]["id"], id.to_string());
        let found = client
            .visit(
                "GET",
                &format!("{path}?q={}", query(&wide(120))),
                Body::Empty,
            )
            .await;
        found.assert_status(200);
        assert_eq!(found.page()["props"]["pagination"]["total"], 0, "{path}");
        let response = client
            .visit(
                "GET",
                &format!("{path}?q={}", query(&wide(121))),
                Body::Empty,
            )
            .await;
        response.assert_status(400);
        assert_eq!(response.page()["props"]["status"], 400);
    }

    // The rejection reason accepts 1000 values after trimming.
    let before = business_records(&instance).await;
    let response = mutate(
        &mut approver,
        "POST",
        &format!("/requests/{id}/reject"),
        json!({"revision": "3", "reason": wide(1001)}),
    )
    .await;
    response.assert_status(303);
    assert_eq!(response.location(), format!("/requests/{id}"));
    let shown = detail(&mut approver, id).await;
    assert!(shown["props"]["errors"]["reason"].is_string());
    assert_eq!(shown["props"]["request"]["status"], "SUBMITTED");
    assert_eq!(business_records(&instance).await, before);
    mutate(
        &mut approver,
        "POST",
        &format!("/requests/{id}/reject"),
        json!({"revision": "3", "reason": wide(1000)}),
    )
    .await
    .assert_status(303);
    let request = &detail(&mut approver, id).await["props"]["request"];
    assert_eq!(request["status"], "REJECTED");
    assert_eq!(request["revision"], "4");
    assert_eq!(request["decision"]["reason"], wide(1000).trim());
    assert_eq!(
        instance
            .db
            .count(&format!(
                "SELECT count(*) FROM audit_records WHERE request_id = {id}"
            ))
            .await,
        4
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn null_characters_return_field_errors_without_business_writes() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let mut approver = signed_in(&instance, &web, APPROVER).await;

    let draft = create_request(&mut requester, "Draft", "Draft body").await;
    let submitted = create_request(&mut requester, "Submitted", "Submitted body").await;
    mutate(
        &mut requester,
        "POST",
        &format!("/requests/{submitted}/submit"),
        json!({"revision": "1"}),
    )
    .await
    .assert_status(303);

    let nul = "Before\u{0}after";
    let cases = [
        (
            "POST",
            "/requests".to_owned(),
            json!({"title": nul, "description": "Valid"}),
            "/requests/create".to_owned(),
            "title",
        ),
        (
            "POST",
            "/requests".to_owned(),
            json!({"title": "Valid", "description": nul}),
            "/requests/create".to_owned(),
            "description",
        ),
        (
            "PATCH",
            format!("/requests/{draft}"),
            json!({"title": nul, "description": "Valid", "revision": "1"}),
            format!("/requests/{draft}/edit"),
            "title",
        ),
        (
            "PATCH",
            format!("/requests/{draft}"),
            json!({"title": "Valid", "description": nul, "revision": "1"}),
            format!("/requests/{draft}/edit"),
            "description",
        ),
        (
            "POST",
            format!("/requests/{submitted}/reject"),
            json!({"reason": nul, "revision": "2"}),
            format!("/requests/{submitted}"),
            "reason",
        ),
    ];
    let before = business_records(&instance).await;
    for (method, path, body, page, field) in cases {
        let client = if field == "reason" {
            &mut approver
        } else {
            &mut requester
        };
        let response = mutate(client, method, &path, body).await;
        response.assert_status(303);
        assert_eq!(response.location(), page, "{method} {path} {field}");
        let shown = client.visit("GET", &page, Body::Empty).await;
        shown.assert_status(200);
        let errors = &shown.page()["props"]["errors"];
        assert_eq!(
            errors[field],
            format!("The {field} field must not contain a null character."),
            "{method} {path}"
        );
        assert_eq!(errors.as_object().unwrap().len(), 1, "{errors}");
        assert_eq!(business_records(&instance).await, before, "{method} {path}");
    }

    // The same requests succeed with valid values.
    create_request(&mut requester, "Valid", "Valid").await;
    mutate(
        &mut requester,
        "PATCH",
        &format!("/requests/{draft}"),
        json!({"title": "Valid", "description": "Line 1\n\tLine 2", "revision": "1"}),
    )
    .await
    .assert_status(303);
    assert_eq!(
        detail(&mut requester, draft).await["props"]["request"]["description"],
        "Line 1\n\tLine 2"
    );
    mutate(
        &mut approver,
        "POST",
        &format!("/requests/{submitted}/reject"),
        json!({"reason": "Over budget", "revision": "2"}),
    )
    .await
    .assert_status(303);
    assert_eq!(
        detail(&mut approver, submitted).await["props"]["request"]["status"],
        "REJECTED"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_health_route_reports_readiness_without_details() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut client = instance.client(&web);

    let response = client.get("/up").await;
    response.assert_status(200);
    assert_eq!(response.json(), json!({"status": "ok"}));

    let name = instance.db.name.clone();
    support::admin_execute(&format!(
        "ALTER DATABASE {name} WITH ALLOW_CONNECTIONS false;
             SELECT pg_terminate_backend(pid) FROM pg_stat_activity
              WHERE datname = '{name}';"
    ))
    .await;
    let response = client.get("/up").await;
    support::admin_execute(&format!(
        "ALTER DATABASE {name} WITH ALLOW_CONNECTIONS true"
    ))
    .await;
    let instance = instance.reconnect().await;
    response.assert_status(503);
    assert_eq!(response.json(), json!({"status": "unavailable"}));

    std::fs::remove_dir_all(&instance.storage.path).unwrap();
    std::fs::write(&instance.storage.path, b"not a directory").unwrap();
    let response = client.get("/up").await;
    response.assert_status(503);
    std::fs::remove_file(&instance.storage.path).unwrap();
    std::fs::create_dir_all(&instance.storage.path).unwrap();
    client.get("/up").await.assert_status(200);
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

fn has_expected_http_completions(log: &str, ids: &[String]) -> bool {
    let complete = log.rsplit_once('\n').map_or("", |(lines, _)| lines);
    let events = completion_events(complete, "HTTP request completed.");
    ids.iter().all(|id| {
        events
            .iter()
            .any(|event| event.get("correlation_id").and_then(Value::as_str) == Some(id.as_str()))
    })
}

#[test]
fn completion_wait_requires_matching_completion_events() {
    let ids = vec!["request-a".to_owned(), "request-b".to_owned()];
    let text_completion = |id: &str| {
        format!(
            "2026-12-10T00:00:00.000000Z  INFO reference::http: HTTP request completed. \
             correlation_id=\"{id}\" operation=\"http.request\" method=\"GET\" status=200 \
             result=\"completed\" duration_ms=3\n"
        )
    };
    let text_other = |id: &str| {
        format!(
            "2026-12-10T00:00:00.000000Z  WARN reference::http: Readiness check failed. \
             correlation_id=\"{id}\" operation=\"http.readiness\"\n"
        )
    };
    let json_completion = |id: &str| {
        format!(
            "{}\n",
            json!({
                "timestamp": "2026-12-10T00:00:00.000000Z",
                "level": "INFO",
                "message": "HTTP request completed.",
                "fields": {
                    "correlation_id": id,
                    "operation": "http.request",
                    "method": "GET",
                    "status": 200,
                    "result": "completed",
                    "duration_ms": 3,
                },
            })
        )
    };
    let json_other = |id: &str| {
        format!(
            "{}\n",
            json!({
                "timestamp": "2026-12-10T00:00:00.000000Z",
                "level": "WARN",
                "message": "Readiness check failed.",
                "fields": { "correlation_id": id, "operation": "http.readiness" },
            })
        )
    };

    for (completion, other) in [
        (
            &text_completion as &dyn Fn(&str) -> String,
            &text_other as &dyn Fn(&str) -> String,
        ),
        (&json_completion, &json_other),
    ] {
        // Ordinary lines that mention both IDs don't satisfy the wait.
        let log = other("request-a") + &other("request-b");
        assert!(!has_expected_http_completions(&log, &ids), "{log}");

        // One completion and an ordinary line for the other ID don't either.
        let log = completion("request-a") + &other("request-b");
        assert!(!has_expected_http_completions(&log, &ids), "{log}");

        // A completion for an unrelated ID doesn't stand in for a missing one.
        let log = completion("request-a") + &completion("request-c");
        assert!(!has_expected_http_completions(&log, &ids), "{log}");

        // An unterminated final line isn't a complete event yet.
        let log = completion("request-a") + completion("request-b").trim_end_matches('\n');
        assert!(!has_expected_http_completions(&log, &ids), "{log}");

        // Both completions, among other lines, end the wait.
        let log = other("request-b")
            + &completion("request-b")
            + &other("request-a")
            + &completion("request-a");
        assert!(has_expected_http_completions(&log, &ids), "{log}");
    }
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

#[tokio::test(flavor = "multi_thread")]
async fn http_completion_logs_correlate_with_responses() {
    const TITLE: &str = "Canary title 5d81";
    const DESCRIPTION: &str = "Canary description 0c47";
    const QUERY: &str = "canaryquery3e19";

    for json_format in [false, true] {
        let mut instance = deployment().await;
        if json_format {
            instance.set("LOG_FORMAT", "json");
        }
        let logs = Directory::create("http-logs");
        let (stdout, stderr) = (logs.path.join("stdout.log"), logs.path.join("stderr.log"));
        let web = instance.web_separated(&stdout, &stderr).await;
        let mut guest = instance.client(&web);
        let mut requester = signed_in(&instance, &web, REQUESTER).await;
        let mut approver = signed_in(&instance, &web, APPROVER).await;
        let id = create_request(&mut requester, "Logged", "Logged draft").await;

        // Each response, with the expected method, result, and category.
        let mut observed: Vec<(Response, &str, &str, Option<&str>)> = Vec::new();
        observed.push((guest.get("/up").await, "GET", "completed", None));
        observed.push((guest.get("/requests").await, "GET", "redirected", None));
        let path = format!("/requests?q={QUERY}");
        let response = requester.visit("GET", &path, Body::Empty).await;
        observed.push((response, "GET", "completed", None));
        let body = json!({ "title": TITLE, "description": DESCRIPTION });
        let response = mutate(&mut requester, "POST", "/requests", body).await;
        observed.push((response, "POST", "redirected", None));
        let response = mutate(
            &mut approver,
            "POST",
            "/requests/999999/submit",
            json!({"revision": "1"}),
        )
        .await;
        observed.push((response, "POST", "rejected", Some("FORBIDDEN")));
        let response = requester
            .visit("GET", "/requests/999999", Body::Empty)
            .await;
        observed.push((response, "GET", "rejected", Some("NOT_FOUND")));
        let response = requester.visit("GET", "/api/requests", Body::Empty).await;
        observed.push((response, "GET", "rejected", Some("NOT_FOUND")));
        let response = requester
            .visit("GET", "/requests?page=0", Body::Empty)
            .await;
        observed.push((response, "GET", "rejected", Some("INVALID_REQUEST")));
        requester.csrf = false;
        let response = requester
            .send(
                "POST",
                "/requests",
                &[("X-XSRF-TOKEN", "forged")],
                form(&[("title", TITLE), ("description", DESCRIPTION)]),
            )
            .await;
        requester.csrf = true;
        assert!(response.header("x-csrf-error").is_some());
        observed.push((response, "POST", "rejected", Some("FORBIDDEN")));

        // A controlled database failure renders the safe Error page.
        instance
            .db
            .execute(
                "CREATE FUNCTION fail_audit() RETURNS trigger LANGUAGE plpgsql AS $$
                 BEGIN RAISE EXCEPTION 'injected audit failure'; END; $$;
                 CREATE TRIGGER fail_audit BEFORE INSERT ON audit_records
                     FOR EACH ROW EXECUTE FUNCTION fail_audit();",
            )
            .await;
        let response = mutate(
            &mut requester,
            "POST",
            &format!("/requests/{id}/submit"),
            json!({"revision": "1"}),
        )
        .await;
        instance
            .db
            .execute("DROP TRIGGER fail_audit ON audit_records; DROP FUNCTION fail_audit();")
            .await;
        let failed_page = response.page();
        assert_eq!(failed_page["component"], "Error");
        observed.push((response, "POST", "failed", Some("HTTP_SERVER_ERROR")));

        // Unavailable private storage makes the health route unavailable.
        std::fs::remove_dir_all(&instance.storage.path).unwrap();
        std::fs::write(&instance.storage.path, b"not a directory").unwrap();
        let response = guest.get("/up").await;
        std::fs::remove_file(&instance.storage.path).unwrap();
        std::fs::create_dir_all(&instance.storage.path).unwrap();
        observed.push((response, "GET", "failed", Some("SERVICE_UNAVAILABLE")));

        let expected_statuses: Vec<u16> = observed.iter().map(|(r, ..)| r.status).collect();
        assert_eq!(
            expected_statuses,
            vec![200, 302, 200, 303, 403, 404, 404, 400, 403, 500, 503]
        );
        let ids: Vec<String> = observed
            .iter()
            .map(|(response, ..)| {
                response
                    .header("x-request-id")
                    .expect("a request ID header")
                    .to_owned()
            })
            .collect();
        let read = || std::fs::read_to_string(&stderr).unwrap();
        assert!(
            eventually(Duration::from_secs(10), || {
                let complete = has_expected_http_completions(&read(), &ids);
                async move { complete }
            })
            .await,
            "{}",
            read()
        );
        web.stop().await;
        let log = read();
        let events = completion_events(&log, "HTTP request completed.");

        // Every completion has the required fields, the response ID, and no
        // duplicate.
        for event in &events {
            for name in [
                "correlation_id",
                "operation",
                "method",
                "status",
                "result",
                "duration_ms",
            ] {
                assert!(event.contains_key(name), "{name} missing in {event:?}");
            }
            assert_eq!(event["operation"], "http.request");
            assert!(event["duration_ms"].is_u64(), "{event:?}");
        }
        let mut seen = std::collections::BTreeSet::new();
        for event in &events {
            assert!(
                seen.insert(event["correlation_id"].as_str().unwrap().to_owned()),
                "duplicate completion {event:?}"
            );
        }
        for ((response, method, result, category), id) in observed.iter().zip(&ids) {
            let matching: Vec<_> = events
                .iter()
                .filter(|event| event["correlation_id"] == id.as_str())
                .collect();
            assert_eq!(matching.len(), 1, "{id}: {log}");
            let event = matching[0];
            assert_eq!(event["status"], u64::from(response.status), "{event:?}");
            assert_eq!(event["method"], *method, "{event:?}");
            assert_eq!(event["result"], *result, "{event:?}");
            assert_eq!(
                event.get("error.category").and_then(Value::as_str),
                *category,
                "{event:?}"
            );
        }
        assert_eq!(
            failed_page["props"]["correlationId"],
            ids[9].as_str(),
            "the Error page and the log share the request ID"
        );

        // No content, credential, or connection detail reaches either stream.
        let output = format!("{log}{}", std::fs::read_to_string(&stdout).unwrap());
        let mut canaries = vec![
            TITLE.to_owned(),
            DESCRIPTION.to_owned(),
            QUERY.to_owned(),
            REQUESTER.to_owned(),
            APPROVER.to_owned(),
            PASSWORD.to_owned(),
            instance.env["APP_KEY"].clone(),
            instance.env["DATABASE_URL"].clone(),
            "postgres://".to_owned(),
        ];
        canaries.extend(requester.cookies.values().cloned());
        for canary in canaries {
            assert!(!output.contains(&canary), "{canary:?} leaked: {output}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn title_filters_preserve_stored_text_and_reject_nulls() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let mut approver = signed_in(&instance, &web, APPROVER).await;
    let target = create_request(&mut requester, "Alpha\nBeta\tGamma", "Description").await;
    let other = create_request(&mut requester, "Unrelated request", "Description").await;
    for id in [target, other] {
        mutate(
            &mut requester,
            "POST",
            &format!("/requests/{id}/submit"),
            json!({ "revision": "1" }),
        )
        .await
        .assert_status(303);
    }
    let before = business_records(&instance).await;

    for (client, path) in [(&mut requester, "/requests"), (&mut approver, "/approvals")] {
        // Inner line feeds and tabs match the stored title literally, with or
        // without surrounding whitespace.
        for term in ["Alpha\nBeta", "Beta\tGamma"] {
            for value in [term.to_owned(), format!("  {term} \t")] {
                let response = client
                    .visit("GET", &format!("{path}?q={}", query(&value)), Body::Empty)
                    .await;
                response.assert_status(200);
                let page = response.page();
                assert_eq!(page["props"]["filters"]["q"], term, "{path} {value:?}");
                assert_eq!(page["props"]["pagination"]["total"], 1, "{path} {value:?}");
                let ids: Vec<&str> = page["props"]["requests"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|request| request["id"].as_str().unwrap())
                    .collect();
                assert_eq!(ids, vec![target.to_string()], "{path} {value:?}");
            }
        }

        // A literal percent sign matches nothing.
        let response = client
            .visit("GET", &format!("{path}?q={}", query("Alpha%")), Body::Empty)
            .await;
        response.assert_status(200);
        assert_eq!(response.page()["props"]["pagination"]["total"], 0);

        // A null character is an invalid query.
        let response = client
            .visit(
                "GET",
                &format!("{path}?q={}", query("Alpha\0Beta")),
                Body::Empty,
            )
            .await;
        response.assert_status(400);
        let page = response.page();
        assert_eq!(page["component"], "Error");
        assert_eq!(page["props"]["status"], 400);
        assert!(page["props"].get("requests").is_none(), "{page}");
        assert_eq!(business_records(&instance).await, before);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn validation_redirect_does_not_authorize_a_stale_edit() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut first = signed_in(&instance, &web, REQUESTER).await;
    let mut second = signed_in(&instance, &web, REQUESTER).await;
    let id = create_request(&mut first, "Original title", "Original description").await;
    let edit = format!("/requests/{id}/edit");
    for client in [&mut first, &mut second] {
        let page = client.visit("GET", &edit, Body::Empty).await.page();
        assert_eq!(page["props"]["request"]["revision"], "1");
    }

    // Another session updates the draft first.
    let response = mutate(
        &mut second,
        "PATCH",
        &format!("/requests/{id}"),
        json!({"title": "Remote title", "description": "Remote description", "revision": "1"}),
    )
    .await;
    response.assert_status(303);
    assert_eq!(
        detail(&mut second, id).await["props"]["request"]["revision"],
        "2"
    );
    let updated = business_records(&instance).await;

    // The stale form fails validation and returns to the edit page, whose
    // properties now carry the newer revision.
    let response = mutate(
        &mut first,
        "PATCH",
        &format!("/requests/{id}"),
        json!({"title": "Local title", "description": "", "revision": "1"}),
    )
    .await;
    response.assert_status(303);
    assert_eq!(response.location(), edit);
    let page = first.visit("GET", &edit, Body::Empty).await.page();
    assert!(page["props"]["errors"]["description"].is_string(), "{page}");
    assert_eq!(page["props"]["request"]["revision"], "2");
    assert_eq!(business_records(&instance).await, updated);

    // Resubmitting the corrected input with its original revision conflicts
    // and keeps the intervening update.
    let response = mutate(
        &mut first,
        "PATCH",
        &format!("/requests/{id}"),
        json!({"title": "Local title", "description": "Corrected description", "revision": "1"}),
    )
    .await;
    response.assert_status(303);
    assert_eq!(response.location(), format!("/requests/{id}"));
    conflict(&feedback(&mut first, &format!("/requests/{id}")).await, id);
    let shown = detail(&mut first, id).await;
    assert_eq!(shown["props"]["request"]["title"], "Remote title");
    assert_eq!(
        shown["props"]["request"]["description"],
        "Remote description"
    );
    assert_eq!(shown["props"]["request"]["revision"], "2");
    assert_eq!(business_records(&instance).await, updated);

    // A fresh edit based on the current revision succeeds.
    let page = first.visit("GET", &edit, Body::Empty).await.page();
    assert_eq!(page["props"]["request"]["revision"], "2");
    let edits = format!(
        "SELECT count(*) FROM audit_records WHERE request_id = {id} AND operation = 'DRAFT_UPDATED'"
    );
    let before_edit = instance.db.count(&edits).await;
    mutate(
        &mut first,
        "PATCH",
        &format!("/requests/{id}"),
        json!({"title": "Local title", "description": "Corrected description", "revision": "2"}),
    )
    .await
    .assert_status(303);
    let shown = detail(&mut first, id).await;
    assert_eq!(shown["props"]["request"]["revision"], "3");
    assert_eq!(shown["props"]["request"]["title"], "Local title");
    assert_eq!(instance.db.count(&edits).await, before_edit + 1);
}
