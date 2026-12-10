// tests/identity.rs: Identity, session, and request protection tests.
//
// Description:
// Exercises sign-in for every role, generic credential errors, session
// renewal and invalidation in the database session store, CSRF rejection,
// and guest and authenticated redirects through the running web role.
//
// Test:
// TEST_DATABASE_URL=postgres://... cargo test --locked --test identity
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
use support::{Body, DEMO_PASSWORD, Instance, SESSION_COOKIE, form, sign_in};

#[tokio::test(flavor = "multi_thread")]
async fn every_role_signs_in_and_sees_its_identity() {
    let instance = Instance::demo().await;
    let web = instance.web().await;

    for (email, role) in [
        ("requester@example.test", "REQUESTER"),
        ("approver@example.test", "APPROVER"),
        ("administrator@example.test", "ADMINISTRATOR"),
    ] {
        let mut client = instance.client(&web);
        let response = sign_in(&mut client, email, DEMO_PASSWORD).await;
        response.assert_status(303);
        assert_eq!(response.location(), "/requests");

        let page = client.visit("GET", "/requests", Body::Empty).await;
        page.assert_status(200);
        let page = page.page();
        assert_eq!(page["component"], "Requests/Index");
        assert_eq!(page["props"]["auth"]["user"]["email"], email);
        assert_eq!(page["props"]["auth"]["user"]["role"], role);
        assert!(page["props"]["auth"]["user"]["id"].is_string());
        assert!(page["props"]["auth"]["user"].get("password").is_none());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_credentials_get_one_generic_error() {
    let instance = Instance::demo().await;
    let web = instance.web().await;

    let mut unknown = instance.client(&web);
    let response = sign_in(&mut unknown, "nobody@example.test", DEMO_PASSWORD).await;
    response.assert_status(303);
    assert_eq!(response.location(), "/login");
    let unknown_page = unknown.visit("GET", "/login", Body::Empty).await.page();

    let mut wrong = instance.client(&web);
    sign_in(&mut wrong, "requester@example.test", "wrong password")
        .await
        .assert_status(303);
    let wrong_page = wrong.visit("GET", "/login", Body::Empty).await.page();

    assert_eq!(
        unknown_page["props"]["errors"],
        wrong_page["props"]["errors"]
    );
    assert_eq!(
        wrong_page["props"]["errors"]["email"],
        "These credentials do not match our records."
    );
    assert!(wrong_page["props"]["auth"]["user"].is_null());

    let mut invalid = instance.client(&web);
    sign_in(&mut invalid, "not-an-email", "")
        .await
        .assert_status(303);
    let invalid_page = invalid.visit("GET", "/login", Body::Empty).await.page();
    assert!(invalid_page["props"]["errors"]["email"].is_string());
    assert!(invalid_page["props"]["errors"]["password"].is_string());
}

#[tokio::test(flavor = "multi_thread")]
async fn sign_in_renews_the_session_and_sign_out_invalidates_it() {
    let instance = Instance::demo().await;
    let web = instance.web().await;
    let mut client = instance.client(&web);

    let response = client.get("/login").await;
    response.assert_status(200);
    let guest_cookie = client.cookies[SESSION_COOKIE].clone();
    let sessions_before = instance.db.count("SELECT count(*) FROM sessions").await;

    sign_in(&mut client, "requester@example.test", DEMO_PASSWORD)
        .await
        .assert_status(303);
    let signed_in_cookie = client.cookies[SESSION_COOKIE].clone();
    assert_ne!(guest_cookie, signed_in_cookie, "the session ID was renewed");
    let user_id = instance.user_id("requester@example.test").await;
    assert_eq!(
        instance
            .db
            .count(&format!(
                "SELECT count(*) FROM sessions WHERE user_id = {user_id}"
            ))
            .await,
        1,
        "the database session store holds the authenticated session"
    );
    assert!(instance.db.count("SELECT count(*) FROM sessions").await >= sessions_before);

    // The old guest session cookie does not carry the authentication.
    let mut stale = instance.client(&web);
    stale
        .cookies
        .insert(SESSION_COOKIE.to_owned(), guest_cookie);
    let response = stale.get("/requests").await;
    response.assert_status(302);
    assert_eq!(response.location(), "/login");

    // Signing out invalidates the authenticated session.
    let mut copied = instance.client(&web);
    copied.cookies = client.cookies.clone();
    let response = client.visit("POST", "/logout", Body::Empty).await;
    response.assert_status(303);
    assert_eq!(response.location(), "/login");
    assert_eq!(
        instance
            .db
            .count(&format!(
                "SELECT count(*) FROM sessions WHERE user_id = {user_id}"
            ))
            .await,
        0
    );
    let response = copied.get("/requests").await;
    response.assert_status(302);
    assert_eq!(response.location(), "/login");
}

#[tokio::test(flavor = "multi_thread")]
async fn guest_and_authenticated_redirects() {
    let instance = Instance::demo().await;
    let web = instance.web().await;
    let mut guest = instance.client(&web);

    let response = guest.get("/").await;
    response.assert_status(302);
    assert_eq!(response.location(), "/login");

    let response = guest.get("/login").await;
    response.assert_status(200);
    assert_eq!(response.page()["component"], "Auth/Login");
    assert!(response.text().starts_with("<!DOCTYPE html>"));

    for path in [
        "/requests",
        "/requests/create",
        "/requests/abc",
        "/requests/1/edit",
        "/approvals",
        "/admin/audit",
        "/requests/1/attachments/1",
    ] {
        let response = guest.get(path).await;
        response.assert_status(302);
        assert_eq!(response.location(), "/login", "{path}");
    }

    let before = instance.db.count("SELECT count(*) FROM requests").await;
    let response = guest
        .post("/requests", form(&[("title", "T"), ("description", "D")]))
        .await;
    response.assert_status(303);
    assert_eq!(response.location(), "/login");
    let response = guest.post("/logout", Body::Empty).await;
    response.assert_status(303);
    assert_eq!(response.location(), "/login");
    assert_eq!(
        instance.db.count("SELECT count(*) FROM requests").await,
        before
    );

    let mut user = instance.client(&web);
    sign_in(&mut user, "requester@example.test", DEMO_PASSWORD)
        .await
        .assert_status(303);
    let response = user.get("/").await;
    response.assert_status(302);
    assert_eq!(response.location(), "/requests");
    let response = user.get("/login").await;
    response.assert_status(302);
    assert_eq!(response.location(), "/requests");

    // The guest-only sign-in action redirects without changing the session.
    let requester = instance.user_id("requester@example.test").await;
    let session = instance
        .db
        .text(&format!(
            "SELECT id FROM sessions WHERE user_id = {requester}"
        ))
        .await;
    let response = sign_in(&mut user, "approver@example.test", DEMO_PASSWORD).await;
    response.assert_status(303);
    assert_eq!(response.location(), "/requests");
    let page = user.visit("GET", "/requests", Body::Empty).await.page();
    assert_eq!(
        page["props"]["auth"]["user"]["email"],
        "requester@example.test"
    );
    assert_eq!(
        instance
            .db
            .text(&format!(
                "SELECT id FROM sessions WHERE user_id = {requester}"
            ))
            .await,
        session
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_csrf_is_rejected_without_a_change() {
    let instance = Instance::demo().await;
    let web = instance.web().await;

    // A sign-in without a CSRF token or same-origin marker does not authenticate.
    let mut guest = instance.client(&web);
    guest.get("/login").await.assert_status(200);
    guest.csrf = false;
    let response = guest
        .send(
            "POST",
            "/login",
            &[("Sec-Fetch-Site", "cross-site")],
            Body::Json(json!({ "email": "requester@example.test", "password": DEMO_PASSWORD })),
        )
        .await;
    response.assert_status(403);
    assert_eq!(
        instance
            .db
            .count("SELECT count(*) FROM sessions WHERE user_id IS NOT NULL")
            .await,
        0
    );

    let mut client = instance.client(&web);
    sign_in(&mut client, "requester@example.test", DEMO_PASSWORD)
        .await
        .assert_status(303);
    client.csrf = false;
    let before = instance.db.count("SELECT count(*) FROM requests").await;
    let response = client
        .send(
            "POST",
            "/requests",
            &[("X-XSRF-TOKEN", "forged")],
            form(&[("title", "Forged"), ("description", "Forged")]),
        )
        .await;
    response.assert_status(403);
    assert_eq!(
        instance.db.count("SELECT count(*) FROM requests").await,
        before
    );

    // The same request with the session token succeeds.
    client.csrf = true;
    let response = client
        .post(
            "/requests",
            form(&[("title", "Real"), ("description", "Real")]),
        )
        .await;
    response.assert_status(303);
    assert_eq!(
        instance.db.count("SELECT count(*) FROM requests").await,
        before + 1
    );
}
