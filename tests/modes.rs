// tests/modes.rs: Mode, configuration, command, and persistence tests.
//
// Description:
// Exercises the compiled application binary in demo and deployment modes:
// demo account seeding, deployment account provisioning and its validation,
// mode-restricted commands, account invariants, configuration and readiness
// failures of the web role and the check command, safe diagnostics, and
// persistence of sessions, requests, and attachments across a restart.
//
// Test:
// TEST_DATABASE_URL=postgres://... cargo test --locked --test modes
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

use std::process::Output;
use std::time::Duration;

use serde_json::json;
use support::smtp::{SmtpServer, Tls};
use support::{
    Body, Directory, Instance, Mode, PASSWORD, Part, create_request, detail, mutate, pdf, sign_in,
    signed_in,
};

const REQUESTER: &str = "requester@reference.test";

/// Environment changes: a value to set, or `None` to unset the key.
type Changes<'a> = Vec<(&'a str, Option<&'a str>)>;

fn combined(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// Require a failed exit with a diagnostic that mentions the expected text
/// and no secret.
fn refused(output: &Output, expected: &str) -> String {
    let text = combined(output);
    assert!(!output.status.success(), "unexpected success: {text}");
    assert!(text.contains(expected), "expected {expected:?} in {text}");
    assert!(
        !text.contains("devpass"),
        "the database password leaked: {text}"
    );
    assert!(
        !text.contains("postgres://"),
        "the database URL leaked: {text}"
    );
    text
}

async fn create_user(instance: &Instance, args: &[&str], password: &str) -> Output {
    let mut all = vec!["reference:create-user"];
    all.extend_from_slice(args);
    instance
        .run_with_input(&all, &format!("{password}\n"))
        .await
}

/// Start the web role and expect it to stop with a failure.
async fn web_refuses(instance: &Instance, expected: &str) {
    let port = instance.port.to_string();
    let output = instance
        .run(&["serve", "--host", "127.0.0.1", "--port", &port])
        .await;
    refused(&output, expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn demo_accounts_are_seeded_and_verified() {
    let instance = Instance::configure(Mode::Demo, &[]).await;

    // Before migrations, readiness fails.
    refused(&instance.run(&["reference:check"]).await, "migrations");
    instance.migrate().await;
    let rerun = instance.run_ok(&["migrate", "--force"]).await;
    assert!(rerun.contains("No pending migrations"), "{rerun}");

    // Before seeding, the account invariants fail.
    refused(&instance.run(&["reference:check"]).await, "each role");
    web_refuses(&instance, "each role").await;

    let first = instance.run_ok(&["reference:seed-demo"]).await;
    assert!(first.contains("3 created, 0 verified"), "{first}");
    let second = instance.run_ok(&["reference:seed-demo"]).await;
    assert!(second.contains("0 created, 3 verified"), "{second}");
    let check = instance.run_ok(&["reference:check"]).await;
    assert!(
        check.contains("The demo configuration is ready."),
        "{check}"
    );
    assert_eq!(
        instance
            .db
            .count("SELECT count(*) FROM users WHERE is_demo AND email LIKE '%@example.test'")
            .await,
        3
    );

    // Deployment-only and demo-only commands.
    let output = create_user(
        &instance,
        &[
            "--email",
            "new@reference.test",
            "--name",
            "New",
            "--role",
            "REQUESTER",
        ],
        PASSWORD,
    )
    .await;
    assert_eq!(output.status.code(), Some(2), "{}", combined(&output));
    let listed = instance.run_ok(&["reference:demo-deliveries"]).await;
    assert!(listed.contains("Intent"), "{listed}");

    // Provisioning rejects a modified demo account without attempting to
    // restore it.
    instance
        .db
        .execute("UPDATE users SET name = 'Changed' WHERE email = 'approver@example.test'")
        .await;
    refused(
        &instance.run(&["reference:seed-demo"]).await,
        "does not match",
    );
    instance
        .db
        .execute("UPDATE users SET name = 'Demo Approver' WHERE email = 'approver@example.test'")
        .await;

    // Demo account provisioning and readiness checks reject a demo database
    // that contains a non-demo account.
    instance
        .db
        .execute(
            "INSERT INTO users (email, name, password, role, is_demo, created_at, updated_at)
             SELECT 'extra@reference.test', 'Extra', password, 'REQUESTER', false, now(), now()
             FROM users LIMIT 1",
        )
        .await;
    refused(&instance.run(&["reference:seed-demo"]).await, "non-demo");
    refused(&instance.run(&["reference:check"]).await, "non-demo");
    web_refuses(&instance, "non-demo").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn deployment_accounts_are_validated_and_provisioned() {
    let instance = Instance::configure(
        Mode::Deployment,
        &[("REFERENCE_TRUSTED_PROXIES", "192.0.2.10")],
    )
    .await;
    instance.migrate().await;

    // Demo seeding and demo delivery inspection are refused.
    refused(
        &instance.run(&["reference:seed-demo"]).await,
        "only available in demo mode",
    );
    assert_eq!(instance.db.count("SELECT count(*) FROM users").await, 0);
    let deliveries = instance.run(&["reference:demo-deliveries"]).await;
    assert_eq!(deliveries.status.code(), Some(2));

    // Invalid input causes the command to exit with code 2, report all safe
    // validation messages, and store no account.
    let cases: [(&[&str], &str, &str); 7] = [
        (
            &[
                "--email",
                "not an email",
                "--name",
                "N",
                "--role",
                "REQUESTER",
            ],
            PASSWORD,
            "valid ASCII email",
        ),
        (
            &[
                "--email",
                "Requester@Example.test",
                "--name",
                "N",
                "--role",
                "REQUESTER",
            ],
            PASSWORD,
            "reserved demo identifier",
        ),
        (
            &[
                "--email",
                "a@reference.test",
                "--name",
                "   ",
                "--role",
                "REQUESTER",
            ],
            PASSWORD,
            "1 to 100 characters",
        ),
        (
            &[
                "--email",
                "a@reference.test",
                "--name",
                &"n".repeat(101),
                "--role",
                "REQUESTER",
            ],
            PASSWORD,
            "1 to 100 characters",
        ),
        (
            &[
                "--email",
                "a@reference.test",
                "--name",
                "N",
                "--role",
                "OWNER",
            ],
            PASSWORD,
            "REQUESTER, APPROVER, or ADMINISTRATOR",
        ),
        (
            &[
                "--email",
                "a@reference.test",
                "--name",
                "N",
                "--role",
                "REQUESTER",
            ],
            "short pass1",
            "between 12 and 72",
        ),
        (
            &[
                "--email",
                "a@reference.test",
                "--name",
                "N",
                "--role",
                "REQUESTER",
            ],
            &"p".repeat(73),
            "between 12 and 72",
        ),
    ];
    for (args, password, expected) in cases {
        let output = create_user(&instance, args, password).await;
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let text = combined(&output);
        assert!(text.contains(expected), "{args:?}: {text}");
        assert!(!text.contains(password), "the password was echoed");
    }
    assert_eq!(instance.db.count("SELECT count(*) FROM users").await, 0);

    // Before provisioning, readiness fails.
    refused(&instance.run(&["reference:check"]).await, "each role");
    web_refuses(&instance, "each role").await;

    // A valid account is stored with a normalized email and a password
    // hash, never the password.
    let output = create_user(
        &instance,
        &[
            "--email",
            "  New.Requester@Reference.TEST ",
            "--name",
            "  Nina New  ",
            "--role",
            "REQUESTER",
        ],
        PASSWORD,
    )
    .await;
    assert!(output.status.success(), "{}", combined(&output));
    assert!(!combined(&output).contains(PASSWORD));
    let stored = instance
        .db
        .rows("SELECT email, name, role, is_demo, password FROM users")
        .await;
    assert_eq!(stored.len(), 1);
    assert_eq!(
        stored[0].get::<_, String>(0),
        "new.requester@reference.test"
    );
    assert_eq!(stored[0].get::<_, String>(1), "Nina New");
    assert_eq!(stored[0].get::<_, String>(2), "REQUESTER");
    assert!(!stored[0].get::<_, bool>(3));
    assert_ne!(stored[0].get::<_, String>(4), PASSWORD);

    // Provisioning with a duplicate email address fails without creating a
    // second database record.
    let output = create_user(
        &instance,
        &[
            "--email",
            "new.requester@reference.test",
            "--name",
            "Again",
            "--role",
            "APPROVER",
        ],
        PASSWORD,
    )
    .await;
    refused(&output, "already exists");
    assert_eq!(instance.db.count("SELECT count(*) FROM users").await, 1);

    // With every role present, readiness passes and the account signs in.
    instance.provision_deployment_accounts().await;
    let check = instance.run_ok(&["reference:check"]).await;
    assert!(
        check.contains("The deployment configuration is ready."),
        "{check}"
    );
    let web = instance.web().await;
    let mut client = instance.client(&web);
    let response = sign_in(&mut client, "new.requester@reference.test", PASSWORD).await;
    response.assert_status(303);
    assert_eq!(response.location(), "/requests");
    web.stop().await;

    // Demo accounts and reserved identifiers violate the deployment
    // invariants.
    instance
        .db
        .execute("UPDATE users SET is_demo = true WHERE email = 'new.requester@reference.test'")
        .await;
    refused(
        &instance.run(&["reference:check"]).await,
        "contains demo accounts",
    );
    web_refuses(&instance, "contains demo accounts").await;
    instance
        .db
        .execute(
            "UPDATE users SET is_demo = false, email = 'requester@example.test'
             WHERE email = 'new.requester@reference.test'",
        )
        .await;
    refused(
        &instance.run(&["reference:check"]).await,
        "reserved demo identifiers",
    );
    let output = instance.run(&["queue:work", "--stop-when-empty"]).await;
    refused(&output, "reserved demo identifiers");
    let output = instance.run(&["schedule:work"]).await;
    refused(&output, "reserved demo identifiers");
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_configuration_stops_every_role_with_a_safe_diagnostic() {
    let base = Instance::deployment("192.0.2.10").await;
    base.run_ok(&["reference:check"]).await;
    let demo_capture = base.capture.path.display().to_string();

    let cases: Vec<(Changes, &str)> = vec![
        (vec![("APP_MODE", Some("staging"))], "APP_MODE"),
        (
            vec![("APP_URL", Some("http://reference.example.test"))],
            "APP_URL",
        ),
        (
            vec![("SESSION_SECURE_COOKIE", Some("false"))],
            "SESSION_SECURE_COOKIE",
        ),
        (vec![("MAIL_MAILER", Some("capture"))], "MAIL_MAILER"),
        (vec![("QUEUE_CONNECTION", Some("sync"))], "QUEUE_CONNECTION"),
        (vec![("CACHE_STORE", Some("memory"))], "CACHE_STORE"),
        (vec![("SESSION_DRIVER", Some("cookie"))], "SESSION_DRIVER"),
        (
            vec![("REFERENCE_PRIVATE_STORAGE_ROOT", None)],
            "REFERENCE_PRIVATE_STORAGE_ROOT",
        ),
        (
            vec![("REFERENCE_PRIVATE_STORAGE_ROOT", Some("relative/path"))],
            "REFERENCE_PRIVATE_STORAGE_ROOT",
        ),
        (
            vec![("REFERENCE_MAIL_CAPTURE_ROOT", Some(demo_capture.as_str()))],
            "REFERENCE_MAIL_CAPTURE_ROOT",
        ),
        (vec![("REFERENCE_SMTP_HOST", None)], "REFERENCE_SMTP_HOST"),
        (
            vec![("REFERENCE_SMTP_PORT", Some("smtp"))],
            "REFERENCE_SMTP_PORT",
        ),
        (
            vec![("REFERENCE_SMTP_TLS", Some("none"))],
            "REFERENCE_SMTP_TLS",
        ),
        (
            vec![("REFERENCE_SMTP_USERNAME", Some("only-user"))],
            "REFERENCE_SMTP_USERNAME",
        ),
        (
            vec![("REFERENCE_REMINDER_AFTER_SECONDS", Some("0"))],
            "REFERENCE_REMINDER_AFTER_SECONDS",
        ),
        (
            vec![("REFERENCE_TRUSTED_PROXIES", None)],
            "REFERENCE_TRUSTED_PROXIES",
        ),
    ];
    for (changes, expected) in cases {
        let mut instance = Instance::configure(Mode::Deployment, &[]).await;
        instance.env = base.env.clone();
        for (key, value) in &changes {
            match value {
                Some(value) => instance.set(key, value),
                None => instance.unset(key),
            }
        }
        refused(&instance.run(&["reference:check"]).await, expected);
        web_refuses(&instance, expected).await;
        let output = instance.run(&["queue:work", "--stop-when-empty"]).await;
        refused(&output, expected);
    }

    // An unreachable database fails readiness without printing the URL.
    let mut unreachable = Instance::configure(Mode::Deployment, &[]).await;
    unreachable.env = base.env.clone();
    unreachable.set(
        "DATABASE_URL",
        "postgres://reference:devpass@127.0.0.1:1/reference",
    );
    refused(&unreachable.run(&["reference:check"]).await, "database");

    // Unusable private storage fails readiness.
    let mut broken = Instance::configure(Mode::Deployment, &[]).await;
    broken.env = base.env.clone();
    let file = broken.storage.path.join("file");
    std::fs::write(&file, b"x").unwrap();
    broken.set("REFERENCE_PRIVATE_STORAGE_ROOT", file.to_str().unwrap());
    refused(&broken.run(&["reference:check"]).await, "storage");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_binary_requires_canonical_deployment_origins_and_encrypted_sessions() {
    let mut deployment = Instance::deployment("192.0.2.10").await;
    for url in [
        "http://reference.example.test",
        "https://reference.example.test/path",
        "https://reference.example.test?x=1",
        "https://reference.example.test#fragment",
        "https://user:validation-only@reference.example.test",
        "https://",
        "https://reference.example.test:99999",
        "https://reference.example.test/",
    ] {
        deployment.set("APP_URL", url);
        assert_all_roles_refuse(
            &deployment,
            "APP_URL must be a canonical HTTPS origin in deployment mode.",
        )
        .await;
    }

    for url in [
        "https://reference.example.test:8443",
        "https://[2001:db8::10]:8443",
        "https://reference.example.test",
    ] {
        deployment.set("APP_URL", url);
        deployment.run_ok(&["reference:check"]).await;
        deployment.web().await.stop().await;
    }

    let demo = Instance::demo().await;
    for (mut instance, email, password) in [
        (deployment, REQUESTER, PASSWORD),
        (demo, "requester@example.test", support::DEMO_PASSWORD),
    ] {
        instance.set("SESSION_ENCRYPT", "false");
        assert_all_roles_refuse(&instance, "SESSION_ENCRYPT must be enabled.").await;

        instance.set("SESSION_ENCRYPT", "true");
        instance.run_ok(&["reference:check"]).await;
        let web = instance.web().await;
        let mut client = instance.client(&web);
        sign_in(&mut client, email, password)
            .await
            .assert_status(303);
        client.get("/requests").await.assert_status(200);
        assert_eq!(
            instance
                .db
                .count("SELECT count(*) FROM sessions WHERE user_id IS NOT NULL")
                .await,
            1
        );
        web.stop().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn runtime_environment_session_policy_and_demo_origin_are_enforced() {
    let deployment = Instance::deployment("192.0.2.10").await;
    let demo = Instance::demo().await;
    let port = demo.port;
    let writes = "SELECT (SELECT count(*) FROM requests) + (SELECT count(*) FROM audit_records)
                 + (SELECT count(*) FROM notification_intents) + (SELECT count(*) FROM sessions)
                 + (SELECT count(*) FROM jobs)";

    for (mut instance, email, password) in [
        (deployment, REQUESTER, PASSWORD),
        (demo, "requester@example.test", support::DEMO_PASSWORD),
    ] {
        let before = instance.db.count(writes).await;
        let key = instance.env["APP_KEY"].clone();
        let mut cases = vec![
            ("APP_ENV", "local".to_owned(), "APP_ENV must be production."),
            (
                "APP_DEBUG",
                "true".to_owned(),
                "APP_DEBUG must be disabled.",
            ),
            (
                "SESSION_LIFETIME",
                "60".to_owned(),
                "SESSION_LIFETIME must be 120 minutes.",
            ),
            (
                "SESSION_SAME_SITE",
                "none".to_owned(),
                "SESSION_SAME_SITE must be lax.",
            ),
        ];
        if instance.mode == Mode::Demo {
            cases.push((
                "SESSION_SECURE_COOKIE",
                "true".to_owned(),
                "SESSION_SECURE_COOKIE must be disabled in demo mode.",
            ));
            for url in [
                format!("http://reference.example.test:{port}"),
                format!("https://127.0.0.1:{port}"),
                format!("http://127.0.0.1:{port}/path"),
                format!("http://127.0.0.1:{port}?x=1"),
                format!("http://127.0.0.1:{port}#fragment"),
                format!("http://user:validation-only@127.0.0.1:{port}"),
                format!("http://127.0.0.1:{port}/"),
                "http://127.0.0.1:0".to_owned(),
            ] {
                cases.push((
                    "APP_URL",
                    url,
                    "APP_URL must be a canonical HTTP loopback origin in demo mode.",
                ));
            }
        }
        for (name, value, diagnostic) in cases {
            let original = instance.env[name].clone();
            instance.set(name, &value);
            let port = instance.port.to_string();
            for args in [
                &["reference:check"][..],
                &["serve", "--host", "127.0.0.1", "--port", &port],
                &["queue:work"],
                &["schedule:work"],
            ] {
                let text = refused(&instance.run(args).await, diagnostic);
                assert!(!text.contains("validation-only"), "URL userinfo leaked");
                assert!(!text.contains(&key), "the application key leaked");
            }
            instance.set(name, &original);
        }
        assert_eq!(
            instance.db.count(writes).await,
            before,
            "a refused role wrote"
        );

        // The valid settings remain ready and serve sign-in and the list.
        instance.run_ok(&["reference:check"]).await;
        let web = instance.web().await;
        let mut client = instance.client(&web);
        sign_in(&mut client, email, password)
            .await
            .assert_status(303);
        client.get("/requests").await.assert_status(200);
        web.stop().await;
    }
}

async fn assert_all_roles_refuse(instance: &Instance, diagnostic: &str) {
    let port = instance.port.to_string();
    for args in [
        &["reference:check"][..],
        &["serve", "--host", "127.0.0.1", "--port", &port],
        &["queue:work"],
        &["schedule:work"],
    ] {
        let text = refused(&instance.run(args).await, diagnostic);
        assert!(!text.contains("validation-only"), "URL userinfo leaked");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn smtp_structure_is_validated_without_connecting_at_startup() {
    const SECRET: &str = "canary smtp secret 9e04";
    let server = SmtpServer::start(Tls::StartTls).await;
    let mut instance = Instance::deployment("192.0.2.10").await;
    instance.set("REFERENCE_SMTP_HOST", "localhost");
    instance.set("REFERENCE_SMTP_PORT", &server.port.to_string());
    instance.set("REFERENCE_SMTP_USERNAME", "reference");
    instance.set("REFERENCE_SMTP_PASSWORD", SECRET);
    let state = "SELECT concat_ws('|',
                     (SELECT count(*) FROM requests), (SELECT count(*) FROM audit_records),
                     (SELECT count(*) FROM notification_intents), (SELECT count(*) FROM sessions),
                     (SELECT count(*) FROM jobs), (SELECT count(*) FROM migrations),
                     (SELECT coalesce(jsonb_agg(to_jsonb(u) ORDER BY id), '[]')::text FROM users u))";
    let before = instance.db.text(state).await;

    // Each invalid value stops every role and the one-shot migration with its
    // diagnostic, before any database write or SMTP connection.
    for (name, value, diagnostic) in [
        (
            "REFERENCE_SMTP_HOST",
            "bad host!",
            "REFERENCE_SMTP_HOST must be a valid DNS host name or IP address.",
        ),
        (
            "MAIL_FROM_ADDRESS",
            "bad address",
            "MAIL_FROM_ADDRESS must be a valid sender email address.",
        ),
        (
            "MAIL_FROM_NAME",
            "   ",
            "MAIL_FROM_NAME must be a nonempty sender name without control characters.",
        ),
        (
            "REFERENCE_SMTP_PORT",
            "+1",
            "REFERENCE_SMTP_PORT must be a TCP port number.",
        ),
    ] {
        let original = instance.env[name].clone();
        instance.set(name, value);
        assert_all_roles_refuse(&instance, diagnostic).await;
        let migrate = instance.run(&["migrate", "--force"]).await;
        let text = refused(&migrate, diagnostic);
        assert!(!text.contains(SECRET), "the SMTP secret leaked");
        let port = instance.port.to_string();
        for args in [
            &["reference:check"][..],
            &["serve", "--host", "127.0.0.1", "--port", &port],
        ] {
            let text = combined(&instance.run(args).await);
            assert!(!text.contains(SECRET), "the SMTP secret leaked: {text}");
        }
        instance.set(name, &original);
    }
    assert_eq!(
        instance.db.text(state).await,
        before,
        "a refused role wrote"
    );
    assert_eq!(server.connections(), 0);

    // A valid configuration starts every role without connecting to the SMTP
    // server.
    instance.run_ok(&["reference:check"]).await;
    let web = instance.web().await;
    let mut client = instance.client(&web);
    client.get("/up").await.assert_status(200);
    for role in [&["queue:work", "--sleep", "1"][..], &["schedule:work"]] {
        let mut child = instance.spawn(role);
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert!(child.try_wait().unwrap().is_none(), "{role:?} stopped");
        child.kill().await.unwrap();
    }
    web.stop().await;
    assert_eq!(server.connections(), 0, "startup opened an SMTP connection");

    // A valid host on an unused local port is ready, and the business
    // workflow continues without a reachable mail server.
    let unused = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = unused.local_addr().unwrap().port().to_string();
    drop(unused);
    instance.set("REFERENCE_SMTP_HOST", "127.0.0.1");
    instance.set("REFERENCE_SMTP_PORT", &port);
    instance.run_ok(&["reference:check"]).await;
    let web = instance.web().await;
    let mut client = instance.client(&web);
    client.get("/up").await.assert_status(200);
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let id = create_request(&mut requester, "Unreachable mail", "Still accepted").await;
    mutate(
        &mut requester,
        "POST",
        &format!("/requests/{id}/submit"),
        json!({ "revision": "1" }),
    )
    .await
    .assert_status(303);
    assert_eq!(
        instance
            .db
            .text(&format!("SELECT status FROM requests WHERE id = {id}"))
            .await
            .as_deref(),
        Some("SUBMITTED")
    );
    for role in [&["queue:work", "--sleep", "1"][..], &["schedule:work"]] {
        let mut child = instance.spawn(role);
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert!(child.try_wait().unwrap().is_none(), "{role:?} stopped");
        child.kill().await.unwrap();
    }
    web.stop().await;
    assert_eq!(server.connections(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn sessions_requests_and_attachments_survive_a_restart() {
    let instance = Instance::deployment("192.0.2.10").await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let id = create_request(&mut requester, "Durable", "Survives a restart").await;
    let response = requester
        .visit(
            "POST",
            &format!("/requests/{id}/attachments"),
            Body::Multipart(vec![
                Part::text("revision", "1"),
                Part::file("file", "durable.pdf", "application/pdf", &pdf()),
            ]),
        )
        .await;
    response.assert_status(303);
    let before = detail(&mut requester, id).await;
    web.stop().await;

    // A new web process on the same database and storage keeps the session
    // and every record.
    let web = instance.web().await;
    let after = detail(&mut requester, id).await;
    assert_eq!(after["props"]["request"], before["props"]["request"]);
    assert_eq!(after["props"]["auth"]["user"]["email"], json!(REQUESTER));
    let url = after["props"]["request"]["attachments"][0]["downloadUrl"]
        .as_str()
        .unwrap()
        .to_owned();
    let download = requester.get(&url).await;
    download.assert_status(200);
    assert_eq!(download.body, pdf());
    let rerun = instance.run_ok(&["migrate", "--force"]).await;
    assert!(rerun.contains("No pending migrations"), "{rerun}");
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn session_cookie_attributes_are_required() {
    let deployment = Instance::deployment("192.0.2.10").await;
    let demo = Instance::demo().await;

    for (mut instance, email, password) in [
        (deployment, REQUESTER, PASSWORD),
        (demo, "requester@example.test", support::DEMO_PASSWORD),
    ] {
        for name in ["SESSION_HTTP_ONLY", "SESSION_PATH", "SESSION_DOMAIN"] {
            assert!(!instance.env.contains_key(name), "{name} is preset");
        }
        // The framework defaults and their explicit equivalents are accepted.
        instance.run_ok(&["reference:check"]).await;
        instance.set("SESSION_HTTP_ONLY", "true");
        instance.set("SESSION_PATH", "/");
        instance.run_ok(&["reference:check"]).await;
        instance.unset("SESSION_HTTP_ONLY");
        instance.unset("SESSION_PATH");

        let key = instance.env["APP_KEY"].clone();
        for (name, value, diagnostic) in [
            (
                "SESSION_HTTP_ONLY",
                "false",
                "SESSION_HTTP_ONLY must be enabled.",
            ),
            ("SESSION_PATH", "/login", "SESSION_PATH must be `/`."),
            (
                "SESSION_DOMAIN",
                "example.test",
                "SESSION_DOMAIN must be unset.",
            ),
        ] {
            instance.set(name, value);
            let port = instance.port.to_string();
            for args in [
                &["reference:check"][..],
                &["serve", "--host", "127.0.0.1", "--port", &port],
                &["queue:work"],
                &["schedule:work"],
            ] {
                let text = refused(&instance.run(args).await, diagnostic);
                assert!(!text.contains(&key), "the application key leaked");
                assert!(!text.contains("example.test"), "the value was echoed");
            }
            instance.unset(name);
        }

        // The issued session cookie carries the required attributes.
        instance.run_ok(&["reference:check"]).await;
        let web = instance.web().await;
        let mut client = instance.client(&web);
        let response = sign_in(&mut client, email, password).await;
        response.assert_status(303);
        let prefix = format!("{}=", support::SESSION_COOKIE);
        let cookies: Vec<&str> = response
            .headers
            .iter()
            .filter(|(name, value)| {
                name.eq_ignore_ascii_case("set-cookie") && value.starts_with(&prefix)
            })
            .map(|(_, value)| value.as_str())
            .collect();
        assert_eq!(cookies.len(), 1, "{:?}", response.headers);
        let attributes: Vec<String> = cookies[0]
            .split(';')
            .skip(1)
            .map(|attribute| attribute.trim().to_ascii_lowercase())
            .collect();
        let has = |expected: &str| attributes.iter().any(|attribute| attribute == expected);
        assert!(has("httponly"), "{}", cookies[0]);
        assert!(has("path=/"), "{}", cookies[0]);
        assert!(has("samesite=lax"), "{}", cookies[0]);
        assert!(
            !attributes
                .iter()
                .any(|attribute| attribute.starts_with("domain")),
            "{}",
            cookies[0]
        );
        assert_eq!(
            has("secure"),
            instance.mode == Mode::Deployment,
            "{}",
            cookies[0]
        );
        web.stop().await;
    }
}

/// A disposable application base path whose public directory belongs to the
/// test, with the repository's assets and resources linked into it.
fn base_fixture() -> Directory {
    let base = Directory::create("base");
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::create_dir_all(base.path.join("public")).unwrap();
    std::fs::create_dir_all(base.path.join("storage")).unwrap();
    std::os::unix::fs::symlink(
        repository.join("public/build"),
        base.path.join("public/build"),
    )
    .unwrap();
    std::os::unix::fs::symlink(repository.join("resources"), base.path.join("resources")).unwrap();
    base
}

/// The readiness probe files below a directory, without following links.
fn probe_files(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).unwrap() {
            let entry = entry.unwrap();
            let file_type = entry.file_type().unwrap();
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with(".readiness-")
            {
                found.push(entry.path());
            } else if file_type.is_dir() {
                pending.push(entry.path());
            }
        }
    }
    found
}

/// Point a symbolic link at a new target, replacing the previous link.
fn relink(link: &std::path::Path, target: &std::path::Path) {
    let _ = std::fs::remove_file(link);
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn readiness_rejects_aliased_private_storage_roots() {
    let inside_public =
        "REFERENCE_PRIVATE_STORAGE_ROOT must not be inside the public asset directory.";
    let capture_public =
        "REFERENCE_MAIL_CAPTURE_ROOT must not be inside the public asset directory.";
    let overlapping = "REFERENCE_MAIL_CAPTURE_ROOT must be separate from the attachment storage.";

    for mut instance in [
        Instance::deployment("192.0.2.10").await,
        Instance::demo().await,
    ] {
        let base = base_fixture();
        let public = base.path.join("public");
        let links = Directory::create("links");
        let separate = Directory::create("separate");
        instance.set("APP_BASE_PATH", base.path.to_str().unwrap());
        let private_link = links.path.join("private-link");
        relink(&private_link, &separate.path);
        let path = |path: &std::path::Path| path.to_str().unwrap().to_owned();
        instance.set("REFERENCE_PRIVATE_STORAGE_ROOT", &path(&private_link));
        instance.run_ok(&["reference:check"]).await;

        // A private root that resolves into the public directory, directly or
        // through a directory that doesn't exist yet, stops every role.
        relink(&private_link, &public);
        assert_all_roles_refuse(&instance, inside_public).await;
        let missing = private_link.join("missing/child");
        instance.set("REFERENCE_PRIVATE_STORAGE_ROOT", &path(&missing));
        assert_all_roles_refuse(&instance, inside_public).await;
        assert!(!public.join("missing").exists());
        assert_eq!(probe_files(&public), Vec::<std::path::PathBuf>::new());
        relink(&private_link, &separate.path);
        instance.set("REFERENCE_PRIVATE_STORAGE_ROOT", &path(&private_link));

        if instance.mode == Mode::Demo {
            let capture = instance.capture.path.clone();
            let capture_link = links.path.join("capture-link");
            for (target, diagnostic) in [
                (public.clone(), capture_public),
                (separate.path.clone(), overlapping),
            ] {
                relink(&capture_link, &target);
                instance.set("REFERENCE_MAIL_CAPTURE_ROOT", &path(&capture_link));
                assert_all_roles_refuse(&instance, diagnostic).await;
                assert_eq!(probe_files(&target), Vec::<std::path::PathBuf>::new());
            }
            instance.set("REFERENCE_MAIL_CAPTURE_ROOT", &path(&capture));

            // A private root that resolves below the capture root.
            relink(&capture_link, &capture);
            let nested = capture_link.join("missing");
            instance.set("REFERENCE_PRIVATE_STORAGE_ROOT", &path(&nested));
            assert_all_roles_refuse(&instance, overlapping).await;
            assert!(!capture.join("missing").exists());
            assert_eq!(probe_files(&capture), Vec::<std::path::PathBuf>::new());
            instance.set("REFERENCE_PRIVATE_STORAGE_ROOT", &path(&private_link));
        }
        assert_eq!(probe_files(&public), Vec::<std::path::PathBuf>::new());

        // Separate storage is accepted through a link and as a directory that
        // readiness creates.
        instance.run_ok(&["reference:check"]).await;
        let created = separate.path.join("created/private");
        instance.set("REFERENCE_PRIVATE_STORAGE_ROOT", &path(&created));
        instance.run_ok(&["reference:check"]).await;
        assert!(created.is_dir());
        instance.set("REFERENCE_PRIVATE_STORAGE_ROOT", &path(&private_link));

        // The health route resolves the paths on every call.
        let web = instance.web().await;
        let mut client = instance.client(&web);
        client.get("/up").await.assert_status(200);
        relink(&private_link, &public);
        let response = client.get("/up").await;
        response.assert_status(503);
        assert_eq!(response.json(), json!({"status": "unavailable"}));
        assert_eq!(probe_files(&public), Vec::<std::path::PathBuf>::new());
        relink(&private_link, &separate.path);
        client.get("/up").await.assert_status(200);
        web.stop().await;
    }
}
