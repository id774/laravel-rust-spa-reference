// tests/sign_in.rs: Sign-in limiter, credential order, and ingress trust tests.
//
// Description:
// Exercises the native token-bucket sign-in limiter through the running web
// role and its database cache, the credential validation, limiter reset, and
// session establishment order, cache failures, and the trusted ingress
// configuration. Requests come from distinct loopback source addresses so that
// listed and unlisted ingress peers are real TCP peers of the web process.
//
// Test:
// TEST_DATABASE_URL=postgres://... cargo test --locked --test sign_in
//
// Requirements:
// Rust 1.99.0 with Cargo and a PostgreSQL 17 server on which the test
// account can create and remove databases. Build the frontend assets as
// described in doc/DEVELOPMENT.md section 6 before running the tests.
// A Linux loopback interface that accepts 127.0.0.0/8 source addresses
// is also required.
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

use std::net::{IpAddr, Ipv4Addr};
use std::time::{Duration, Instant};

use serde_json::json;
use support::{
    Body, DEMO_PASSWORD, HttpClient, Instance, Mode, PASSWORD, Response, limiter_cache_key,
};

const CREDENTIAL_ERROR: &str = "These credentials do not match our records.";

fn loopback(last: u8) -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(127, 0, 0, last))
}

async fn attempt(
    client: &mut HttpClient,
    email: &str,
    password: &str,
    headers: &[(&str, &str)],
) -> Response {
    if client.version.is_none() {
        client.get("/login").await;
    }
    let version = client.version.clone().unwrap_or_default();
    let mut all = vec![
        ("X-Inertia", "true"),
        ("X-Inertia-Version", version.as_str()),
        ("X-Requested-With", "XMLHttpRequest"),
    ];
    all.extend_from_slice(headers);
    client
        .send(
            "POST",
            "/login",
            &all,
            Body::Json(json!({ "email": email, "password": password })),
        )
        .await
}

async fn credential_error(client: &mut HttpClient) -> serde_json::Value {
    let page = client.visit("GET", "/login", Body::Empty).await;
    page.assert_status(200);
    page.page()["props"]["errors"]["email"].clone()
}

async fn limiter_entry(instance: &Instance, email: &str, ip: &str) -> i64 {
    let key = limiter_cache_key(email, ip);
    instance
        .db
        .count(&format!(
            "SELECT count(*) FROM cache WHERE key LIKE '%{key}'"
        ))
        .await
}

async fn authenticated_sessions(instance: &Instance) -> i64 {
    instance
        .db
        .count("SELECT count(*) FROM sessions WHERE user_id IS NOT NULL")
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn the_token_bucket_limits_and_refills_sign_in_attempts() {
    let instance = Instance::demo().await;
    let web = instance.web().await;
    let email = "requester@example.test";
    let mut client = instance.client(&web);

    let started = Instant::now();
    for _ in 0..5 {
        let response = attempt(&mut client, email, "wrong password", &[]).await;
        response.assert_status(303);
        assert_eq!(response.location(), "/login");
        assert_eq!(credential_error(&mut client).await, CREDENTIAL_ERROR);
    }
    assert_eq!(limiter_entry(&instance, email, "127.0.0.1").await, 1);

    // The rate limiter rejects the next attempt before credentials are
    // verified, so the user cannot sign in even with the correct password.
    let limited = attempt(&mut client, email, DEMO_PASSWORD, &[]).await;
    limited.assert_status(429);
    let retry_after: u64 = limited
        .header("retry-after")
        .expect("a Retry-After header")
        .parse()
        .unwrap();
    assert!(retry_after > 0);
    let page = limited.page();
    assert_eq!(page["component"], "Error");
    assert_eq!(page["props"]["status"], 429);
    assert_eq!(authenticated_sessions(&instance).await, 0);

    // Another address-and-email pair has its own quota, with the same
    // generic error for an unknown account and a wrong password.
    let mut other = instance.client(&web);
    let response = attempt(&mut other, "unknown@example.test", "wrong password", &[]).await;
    response.assert_status(303);
    assert_eq!(credential_error(&mut other).await, CREDENTIAL_ERROR);
    let response = attempt(&mut other, "approver@example.test", "wrong password", &[]).await;
    response.assert_status(303);
    assert_eq!(credential_error(&mut other).await, CREDENTIAL_ERROR);

    // After one token is replenished, one further attempt is allowed before
    // sixty seconds have passed, and the credentials are evaluated normally.
    tokio::time::sleep(Duration::from_secs(retry_after + 1)).await;
    let response = attempt(&mut client, email, "wrong password", &[]).await;
    response.assert_status(303);
    assert_eq!(credential_error(&mut client).await, CREDENTIAL_ERROR);
    attempt(&mut client, email, DEMO_PASSWORD, &[])
        .await
        .assert_status(429);

    tokio::time::sleep(Duration::from_secs(13)).await;
    let response = attempt(&mut client, email, DEMO_PASSWORD, &[]).await;
    assert!(started.elapsed() < Duration::from_secs(60));
    response.assert_status(303);
    assert_eq!(response.location(), "/requests");
    assert_eq!(authenticated_sessions(&instance).await, 1);
    assert_eq!(
        limiter_entry(&instance, email, "127.0.0.1").await,
        0,
        "a successful sign-in resets the key"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn credentials_are_validated_before_the_limiter_is_cleared_and_the_session_starts() {
    let instance = Instance::demo().await;
    let web = instance.web().await;
    let email = "approver@example.test";

    // A wrong password consumes a token and leaves the key in place.
    let mut client = instance.client(&web);
    attempt(&mut client, email, "wrong password", &[])
        .await
        .assert_status(303);
    assert_eq!(limiter_entry(&instance, email, "127.0.0.1").await, 1);

    // Make clearing the key fail. The user must not be signed in even when the
    // credentials are valid.
    instance
        .db
        .execute(
            "CREATE FUNCTION reject_limiter_clear() RETURNS trigger LANGUAGE plpgsql AS $$
             BEGIN
                 IF OLD.key LIKE '%rate_limit:%' THEN
                     RAISE EXCEPTION 'injected limiter clear failure';
                 END IF;
                 RETURN OLD;
             END;
             $$;
             CREATE TRIGGER reject_limiter_clear BEFORE DELETE ON cache
                 FOR EACH ROW EXECUTE FUNCTION reject_limiter_clear();",
        )
        .await;
    let response = attempt(&mut client, email, DEMO_PASSWORD, &[]).await;
    response.assert_status(500);
    assert_eq!(response.page()["component"], "Error");
    assert_eq!(authenticated_sessions(&instance).await, 0);
    let response = client.get("/requests").await;
    response.assert_status(302);
    assert_eq!(response.location(), "/login");
    assert_eq!(limiter_entry(&instance, email, "127.0.0.1").await, 1);

    // Once the key can be cleared, the same credentials clear it and then
    // establish the session.
    instance
        .db
        .execute("DROP TRIGGER reject_limiter_clear ON cache")
        .await;
    let response = attempt(&mut client, email, DEMO_PASSWORD, &[]).await;
    response.assert_status(303);
    assert_eq!(response.location(), "/requests");
    assert_eq!(limiter_entry(&instance, email, "127.0.0.1").await, 0);
    assert_eq!(authenticated_sessions(&instance).await, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cache_failure_fails_safely_without_authenticating() {
    let instance = Instance::demo().await;
    let web = instance.web().await;
    let mut client = instance.client(&web);
    client.get("/login").await.assert_status(200);

    instance
        .db
        .execute("ALTER TABLE cache RENAME TO cache_unavailable")
        .await;
    let response = attempt(&mut client, "requester@example.test", DEMO_PASSWORD, &[]).await;
    instance
        .db
        .execute("ALTER TABLE cache_unavailable RENAME TO cache")
        .await;

    response.assert_status(500);
    let page = response.page();
    assert_eq!(page["component"], "Error");
    assert!(page["props"]["correlationId"].is_string());
    assert!(!response.text().contains("cache_unavailable"));
    assert_eq!(authenticated_sessions(&instance).await, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn demo_ignores_forged_forwarding_headers() {
    for setting in [None, Some("   ")] {
        let mut instance = Instance::demo().await;
        match setting {
            Some(setting) => instance.set("REFERENCE_TRUSTED_PROXIES", setting),
            None => instance.unset("REFERENCE_TRUSTED_PROXIES"),
        }
        assert_demo_ignores_forged_headers(&instance).await;
    }
}

async fn assert_demo_ignores_forged_headers(instance: &Instance) {
    let web = instance.web().await;
    let email = "requester@example.test";
    let mut client = instance.client(&web);

    for index in 0..5 {
        let forged = format!("198.51.100.{index}");
        let forwarded = format!("for={forged}");
        attempt(
            &mut client,
            email,
            "wrong password",
            &[("X-Forwarded-For", &forged), ("Forwarded", &forwarded)],
        )
        .await
        .assert_status(303);
        assert_eq!(credential_error(&mut client).await, CREDENTIAL_ERROR);
    }
    let response = attempt(
        &mut client,
        email,
        "wrong password",
        &[
            ("X-Forwarded-For", "203.0.113.99"),
            ("Forwarded", "for=203.0.113.99"),
        ],
    )
    .await;
    response.assert_status(429);
    assert_eq!(limiter_entry(instance, email, "127.0.0.1").await, 1);
    assert_eq!(limiter_entry(instance, email, "198.51.100.0").await, 0);
    assert_eq!(limiter_entry(instance, email, "203.0.113.99").await, 0);
    assert_eq!(
        instance
            .db
            .count("SELECT count(*) FROM cache WHERE key LIKE '%rate_limit:%'")
            .await,
        1
    );
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn deployment_trusts_only_the_listed_ingress_peer() {
    let instance = Instance::deployment("127.0.0.2").await;
    let web = instance.web_on(IpAddr::V4(Ipv4Addr::UNSPECIFIED)).await;
    let server = std::net::SocketAddr::new(loopback(1), instance.port);
    let email = "requester@reference.test";

    // The listed ingress replaces the forwarding information with its own
    // view of the client, and each client address has its own quota.
    let mut ingress = HttpClient::new(server, instance.host()).with_source(loopback(2));
    for _ in 0..5 {
        attempt(
            &mut ingress,
            email,
            "wrong password",
            &[("X-Forwarded-For", "198.51.100.10")],
        )
        .await
        .assert_status(303);
    }
    attempt(
        &mut ingress,
        email,
        "wrong password",
        &[("X-Forwarded-For", "198.51.100.10")],
    )
    .await
    .assert_status(429);
    assert_eq!(limiter_entry(&instance, email, "198.51.100.10").await, 1);
    assert_eq!(limiter_entry(&instance, email, "127.0.0.2").await, 0);

    let mut second = HttpClient::new(server, instance.host()).with_source(loopback(2));
    let response = attempt(
        &mut second,
        email,
        PASSWORD,
        &[("X-Forwarded-For", "198.51.100.11")],
    )
    .await;
    response.assert_status(303);
    assert_eq!(response.location(), "/requests");

    // An unlisted peer cannot change its address with forged headers.
    let mut direct = HttpClient::new(server, instance.host()).with_source(loopback(3));
    for index in 0..5 {
        let forged = format!("203.0.113.{index}");
        let forwarded = format!("for={forged}");
        attempt(
            &mut direct,
            email,
            "wrong password",
            &[("X-Forwarded-For", &forged), ("Forwarded", &forwarded)],
        )
        .await
        .assert_status(303);
    }
    attempt(
        &mut direct,
        email,
        PASSWORD,
        &[
            ("X-Forwarded-For", "203.0.113.200"),
            ("Forwarded", "for=203.0.113.200"),
        ],
    )
    .await
    .assert_status(429);
    assert_eq!(limiter_entry(&instance, email, "127.0.0.3").await, 1);
    assert_eq!(limiter_entry(&instance, email, "203.0.113.0").await, 0);
    assert_eq!(limiter_entry(&instance, email, "203.0.113.200").await, 0);

    web.stop().await;
}

async fn startup_fails(instance: &Instance) -> (Option<i32>, Option<i32>, String) {
    let web = instance.run(&[]).await;
    let check = instance.run(&["reference:check"]).await;
    let diagnostics = format!(
        "{}{}",
        String::from_utf8_lossy(&web.stderr),
        String::from_utf8_lossy(&check.stderr)
    );
    (web.status.code(), check.status.code(), diagnostics)
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_trusted_proxy_settings_fail_startup_and_the_check() {
    let mut instance = Instance::deployment("192.0.2.10").await;

    let invalid = [
        None,
        Some(""),
        Some("   "),
        Some("192.0.2.10,,192.0.2.11"),
        Some("192.0.2.10, "),
        Some("*"),
        Some("192.0.2.0/24"),
        Some("ingress.example.test"),
        Some("192.0.2.10:443"),
        Some("[2001:db8::10]:443"),
        Some("192.0.2.300"),
        Some("0.0.0.0"),
        Some("::"),
    ];
    for value in invalid {
        match value {
            Some(value) => instance.set("REFERENCE_TRUSTED_PROXIES", value),
            None => instance.unset("REFERENCE_TRUSTED_PROXIES"),
        }
        let (web, check, diagnostics) = startup_fails(&instance).await;
        assert!(
            web.is_some_and(|code| code != 0),
            "{value:?} started the web role"
        );
        assert!(
            check.is_some_and(|code| code != 0),
            "{value:?} passed the check"
        );
        assert!(
            diagnostics.contains("REFERENCE_TRUSTED_PROXIES"),
            "{value:?}: {diagnostics}"
        );
        assert!(!diagnostics.contains(&instance.db.url));
    }

    // Valid IPv4 and IPv6 addresses with surrounding whitespace and repeats.
    instance.set(
        "REFERENCE_TRUSTED_PROXIES",
        " 192.0.2.10 , 2001:db8::10,192.0.2.10, 2001:DB8:0::10 ",
    );
    let output = instance.run(&["reference:check"]).await;
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let web = instance.web().await;
    let mut client = instance.client(&web);
    let health = client.get("/up").await;
    health.assert_status(200);
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn demo_accepts_only_an_empty_trusted_proxy_setting() {
    let mut instance = Instance::configure(Mode::Demo, &[]).await;
    instance.migrate().await;
    instance.run_ok(&["reference:seed-demo"]).await;

    instance.unset("REFERENCE_TRUSTED_PROXIES");
    assert_eq!(
        instance.run(&["reference:check"]).await.status.code(),
        Some(0)
    );
    instance.set("REFERENCE_TRUSTED_PROXIES", "  ");
    assert_eq!(
        instance.run(&["reference:check"]).await.status.code(),
        Some(0)
    );

    instance.set("REFERENCE_TRUSTED_PROXIES", "127.0.0.2");
    let (web, check, diagnostics) = startup_fails(&instance).await;
    assert!(web.is_some_and(|code| code != 0));
    assert!(check.is_some_and(|code| code != 0));
    assert!(diagnostics.contains("REFERENCE_TRUSTED_PROXIES"));
}
