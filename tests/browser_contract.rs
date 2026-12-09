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
// A PostgreSQL 17 server that the test account may create databases on.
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

use serde_json::{Value, json};
use support::{
    Body, Instance, create_request, detail, feedback, form, mutate, provision, signed_in,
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
