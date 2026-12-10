// tests/attachments.rs: Private attachment upload, download, and cleanup tests.
//
// Description:
// Exercises attachments through the running web role, real PostgreSQL, and
// a private storage directory: accepted formats and sizes, unsafe names, the
// multipart body limit, private download headers, association and access
// checks, storage failures, recoverable staging objects, removal with
// deferred physical deletion, the cleanup command and its row locks, the
// listing order, and an upload and a submission performed concurrently.
//
// Test:
// TEST_DATABASE_URL=postgres://... cargo test --locked --test attachments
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

use std::path::PathBuf;

use serde_json::{Value, json};
use support::{
    Body, HttpClient, Instance, Part, create_request, detail, feedback, jpeg, mutate, pdf, png,
    provision, signed_in, stored_files,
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

async fn upload(
    client: &mut HttpClient,
    id: i64,
    revision: &str,
    name: &str,
    content_type: &str,
    bytes: &[u8],
) -> support::Response {
    client
        .visit(
            "POST",
            &format!("/requests/{id}/attachments"),
            Body::Multipart(vec![
                Part::text("revision", revision),
                Part::file("file", name, content_type, bytes),
            ]),
        )
        .await
}

/// Upload a file, verify that the upload succeeds, and return the details of
/// the new attachment.
async fn attach(client: &mut HttpClient, id: i64, name: &str, bytes: &[u8]) -> Value {
    let revision = detail(client, id).await["props"]["request"]["revision"]
        .as_str()
        .unwrap()
        .to_owned();
    let response = upload(
        client,
        id,
        &revision,
        name,
        "application/octet-stream",
        bytes,
    )
    .await;
    response.assert_status(303);
    assert_eq!(response.location(), format!("/requests/{id}"));
    let shown = detail(client, id).await;
    assert_eq!(shown["flash"]["feedback"]["kind"], "success", "{shown}");
    shown["props"]["request"]["attachments"]
        .as_array()
        .unwrap()
        .last()
        .cloned()
        .unwrap()
}

/// The field error that the detail page shows after a rejected upload.
async fn file_error(client: &mut HttpClient, id: i64, response: &support::Response) -> String {
    response.assert_status(303);
    assert_eq!(response.location(), format!("/requests/{id}"));
    detail(client, id).await["props"]["errors"]["file"]
        .as_str()
        .unwrap_or_else(|| panic!("no file error"))
        .to_owned()
}

fn objects(instance: &Instance) -> Vec<String> {
    stored_files(&instance.storage.path)
}

fn object_path(instance: &Instance, key: &str) -> PathBuf {
    instance.storage.path.join("attachments").join(key)
}

async fn key_of(instance: &Instance, attachment_id: &str) -> String {
    instance
        .db
        .text(&format!(
            "SELECT storage_key::text FROM attachments WHERE id = {attachment_id}"
        ))
        .await
        .unwrap()
}

async fn revision_of(instance: &Instance, id: i64) -> i64 {
    instance
        .db
        .id(&format!("SELECT revision FROM requests WHERE id = {id}"))
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn uploads_are_validated_by_name_size_and_signature() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let id = create_request(&mut requester, "Files", "Attachments").await;

    // Accepted formats, with case-insensitive extensions and an ignored
    // multipart content type.
    let first = attach(&mut requester, id, "Quote.PDF", &pdf()).await;
    assert_eq!(first["name"], "Quote.PDF");
    assert_eq!(first["mediaType"], "application/pdf");
    assert_eq!(first["size"], pdf().len());
    assert_eq!(
        first["downloadUrl"],
        format!(
            "/requests/{id}/attachments/{}",
            first["id"].as_str().unwrap()
        )
    );
    assert_eq!(
        attach(&mut requester, id, "diagram.png", &png()).await["mediaType"],
        "image/png"
    );
    assert_eq!(
        attach(&mut requester, id, "photo.jpg", &jpeg()).await["mediaType"],
        "image/jpeg"
    );
    assert_eq!(
        attach(&mut requester, id, "scan.JPEG", &jpeg()).await["mediaType"],
        "image/jpeg"
    );
    let unicode = "é".repeat(251) + ".pdf";
    assert_eq!(
        attach(&mut requester, id, &unicode, &pdf()).await["name"],
        unicode
    );

    // A file of exactly 10 MiB is accepted.
    let mut largest = pdf();
    largest.resize(10 * 1024 * 1024, b' ');
    assert_eq!(
        attach(&mut requester, id, "largest.pdf", &largest).await["size"],
        largest.len()
    );

    let accepted = instance
        .db
        .count(&format!(
            "SELECT count(*) FROM attachments WHERE request_id = {id}"
        ))
        .await;
    assert_eq!(accepted, 6);
    assert_eq!(objects(&instance).len(), 6);
    assert_eq!(
        instance
            .db
            .count(
                "SELECT count(*) FROM file_objects WHERE state = 'LIVE' AND cleanup_after IS NULL"
            )
            .await,
        6
    );
    assert_eq!(
        instance
            .db
            .count(&format!(
                "SELECT count(*) FROM audit_records WHERE request_id = {id} AND operation = 'ATTACHMENT_ADDED'"
            ))
            .await,
        6
    );
    // Storage keys are canonical lowercase UUIDs, and no user input reaches
    // the storage path.
    for path in objects(&instance) {
        let key = path
            .strip_prefix("attachments/")
            .expect("under attachments/");
        assert_eq!(key.len(), 36);
        assert!(
            key.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase() || c == '-')
        );
    }

    // Rejected files: each leaves the request, registry, and storage as
    // they were.
    let revision = revision_of(&instance, id).await.to_string();
    let mut too_large = pdf();
    too_large.resize(10 * 1024 * 1024 + 1, b' ');
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty.pdf", Vec::new()),
        ("too-large.pdf", too_large),
        ("animation.gif", b"GIF89a".to_vec()),
        ("no-extension", pdf()),
        ("mismatch.png", pdf()),
        ("mismatch.pdf", png()),
        ("..", pdf()),
        ("a/b.pdf", pdf()),
        (r"a\\b.pdf", pdf()),
        ("tab\there.pdf", pdf()),
    ];
    let overlong = "a".repeat(252) + ".pdf";
    let mut cases = cases;
    cases.push((&overlong, pdf()));
    for (name, bytes) in cases {
        let response = upload(
            &mut requester,
            id,
            &revision,
            name,
            "application/pdf",
            &bytes,
        )
        .await;
        let message = file_error(&mut requester, id, &response).await;
        assert!(!message.is_empty(), "{name:?}");
    }

    // Missing file and missing revision fields.
    let response = requester
        .visit(
            "POST",
            &format!("/requests/{id}/attachments"),
            Body::Multipart(vec![Part::text("revision", &revision)]),
        )
        .await;
    file_error(&mut requester, id, &response).await;
    let response = requester
        .visit(
            "POST",
            &format!("/requests/{id}/attachments"),
            Body::Multipart(vec![Part::file("file", "a.pdf", "application/pdf", &pdf())]),
        )
        .await;
    response.assert_status(303);
    assert!(detail(&mut requester, id).await["props"]["errors"]["revision"].is_string());

    // The complete multipart body is limited to 12 MiB.
    let mut huge = pdf();
    huge.resize(12 * 1024 * 1024 + 1, b' ');
    let response = upload(
        &mut requester,
        id,
        &revision,
        "huge.pdf",
        "application/pdf",
        &huge,
    )
    .await;
    response.assert_status(413);

    assert_eq!(revision_of(&instance, id).await.to_string(), revision);
    assert_eq!(objects(&instance).len(), 6);
    assert_eq!(
        instance.db.count("SELECT count(*) FROM file_objects").await,
        6
    );
    assert_eq!(
        instance
            .db
            .count(&format!(
                "SELECT count(*) FROM attachments WHERE request_id = {id}"
            ))
            .await,
        6
    );
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn malformed_closing_boundary_does_not_create_an_attachment() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let id = create_request(&mut requester, "Files", "Attachments").await;

    let body = |closing: &[u8]| {
        let mut body = b"--b\r\nContent-Disposition: form-data; name=\"revision\"\r\n\r\n1\r\n\
--b\r\nContent-Disposition: form-data; name=\"file\"; filename=\"quote.pdf\"\r\n\
Content-Type: application/pdf\r\n\r\n"
            .to_vec();
        body.extend_from_slice(&pdf());
        body.extend_from_slice(b"\r\n");
        body.extend_from_slice(closing);
        body
    };
    let state = async || {
        instance
            .db
            .text(&format!(
                "SELECT json_build_array(
                     (SELECT row_to_json(r) FROM requests r WHERE r.id = {id}),
                     (SELECT coalesce(json_agg(a ORDER BY a.id), '[]') FROM audit_records a),
                     (SELECT coalesce(json_agg(t ORDER BY t.id), '[]') FROM attachments t),
                     (SELECT coalesce(json_agg(f ORDER BY f.storage_key), '[]') FROM file_objects f)
                 )::text"
            ))
            .await
            .unwrap()
    };

    // A malformed closing delimiter takes the existing field error path
    // without storage work or business writes.
    let before = (state().await, objects(&instance));
    for closing in [b"--b--garbage".as_slice(), b"--b---", b"--b-- \tjunk\r\n"] {
        let response = requester
            .visit(
                "POST",
                &format!("/requests/{id}/attachments"),
                Body::Raw("multipart/form-data; boundary=b".to_owned(), body(closing)),
            )
            .await;
        response.assert_status(303);
        assert_eq!(response.location(), format!("/requests/{id}"));
        let shown = detail(&mut requester, id).await;
        assert!(shown["props"]["errors"]["file"].is_string(), "{shown}");
        assert_eq!(shown["props"]["request"]["attachments"], json!([]));
        assert_eq!((state().await, objects(&instance)), before);
    }

    // The same body with a valid closing delimiter is stored.
    let response = requester
        .visit(
            "POST",
            &format!("/requests/{id}/attachments"),
            Body::Raw(
                "multipart/form-data; boundary=b".to_owned(),
                body(b"--b--\r\n"),
            ),
        )
        .await;
    response.assert_status(303);
    assert_eq!(response.location(), format!("/requests/{id}"));
    let shown = detail(&mut requester, id).await;
    assert_eq!(shown["flash"]["feedback"]["kind"], "success", "{shown}");
    let attachment = &shown["props"]["request"]["attachments"][0];
    assert_eq!(attachment["name"], "quote.pdf");
    assert_eq!(attachment["mediaType"], "application/pdf");
    assert_eq!(attachment["size"], pdf().len());
    assert_eq!(revision_of(&instance, id).await, 2);
    let key = key_of(&instance, attachment["id"].as_str().unwrap()).await;
    assert_eq!(std::fs::read(object_path(&instance, &key)).unwrap(), pdf());
    assert_eq!(objects(&instance).len(), 1);
    assert_eq!(
        instance
            .db
            .count("SELECT count(*) FROM file_objects WHERE state = 'LIVE'")
            .await,
        1
    );
    assert_eq!(
        instance
            .db
            .count(&format!(
                "SELECT count(*) FROM audit_records WHERE request_id = {id}
                  AND operation = 'ATTACHMENT_ADDED'"
            ))
            .await,
        1
    );
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn malformed_multipart_metadata_does_not_create_an_attachment() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let id = create_request(&mut requester, "Files", "Attachments").await;
    detail(&mut requester, id).await;

    // A complete body delimited by the given boundary, with extra header
    // lines in the file part.
    let body = |boundary: &str, headers: &str| {
        let mut body = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"revision\"\r\n\r\n1\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"file\"; \
             filename=\"quote.pdf\"\r\nContent-Type: application/pdf\r\n{headers}\r\n"
        )
        .into_bytes();
        body.extend_from_slice(&pdf());
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        body
    };
    let state = async || {
        instance
            .db
            .text(&format!(
                "SELECT json_build_array(
                     (SELECT row_to_json(r) FROM requests r WHERE r.id = {id}),
                     (SELECT coalesce(json_agg(a ORDER BY a.id), '[]') FROM audit_records a),
                     (SELECT coalesce(json_agg(t ORDER BY t.id), '[]') FROM attachments t),
                     (SELECT coalesce(json_agg(f ORDER BY f.storage_key), '[]') FROM file_objects f)
                 )::text"
            ))
            .await
            .unwrap()
    };

    // The framework rejects metadata that its multipart reader can't parse
    // with HTTP 400. The application rejects the rest with a file field error.
    let long = "b".repeat(71);
    let mut cases: Vec<(String, Vec<u8>, u16)> = [
        ("multipart/form-data; boundary=b; boundary=b", "b", 400),
        ("multipart/form-data; boundary=b; boundary=c", "b", 400),
        ("multipart/form-data; boundary=b; BOUNDARY=b", "b", 400),
        ("multipart/form-data", "b", 400),
        ("multipart/form-data; boundary=", "b", 400),
        ("multipart/form-data; boundary=\"b", "b", 400),
        ("multipart/form-data; boundary=b\"", "b", 400),
        ("multipart/form-data; boundary=b; invalid", "b", 400),
        (&format!("multipart/form-data; boundary={long}"), &long, 303),
        ("multipart/form-data; boundary=\"b \"", "b ", 303),
        ("multipart/form-data; boundary=\"a#b\"", "a#b", 303),
        ("multipart/form-data; boundary=b; x=1; x=2", "b", 303),
    ]
    .iter()
    .map(|(content_type, boundary, status)| {
        ((*content_type).to_owned(), body(boundary, ""), *status)
    })
    .collect();
    for headers in [
        "BadHeader\r\n",
        ": value\r\n",
        "Bad Name: value\r\n",
        "X-Test : value\r\n",
        "X-Test: value\r\n\tcontinued\r\n",
        "X-Test: value\nmore\r\n",
        "X-Test: value\rmore\r\n",
        "X-Test: a\0b\r\n",
        "X-Test: a\x7fb\r\n",
    ] {
        cases.push((
            "multipart/form-data; boundary=b".to_owned(),
            body("b", headers),
            400,
        ));
    }
    let count = |status: u16| cases.iter().filter(|case| case.2 == status).count();
    assert_eq!((count(400), count(303)), (17, 4));

    let before = (state().await, objects(&instance));
    for (content_type, bytes, status) in cases {
        let context = format!("{content_type:?} {:?}", String::from_utf8_lossy(&bytes));
        let response = requester
            .visit(
                "POST",
                &format!("/requests/{id}/attachments"),
                Body::Raw(content_type, bytes),
            )
            .await;
        assert_eq!(response.status, status, "{context}");
        if status == 400 {
            let page = response.page();
            assert_eq!(page["component"], "Error", "{context}");
            assert_eq!(page["props"]["status"], 400, "{context}");
        } else {
            assert_eq!(response.location(), format!("/requests/{id}"), "{context}");
        }
        let shown = detail(&mut requester, id).await;
        if status == 303 {
            assert!(
                shown["props"]["errors"]["file"].is_string(),
                "{context}: {shown}"
            );
        }
        assert!(shown["flash"]["feedback"].is_null(), "{shown}");
        assert_eq!(shown["props"]["request"]["attachments"], json!([]));
        assert_eq!(shown["props"]["request"]["revision"], "1");
        assert_eq!((state().await, objects(&instance)), before, "{context}");
    }

    // Well-formed metadata with an unknown parameter and header is stored.
    let added = async || {
        instance
            .db
            .count(&format!(
                "SELECT count(*) FROM audit_records
                 WHERE request_id = {id} AND operation = 'ATTACHMENT_ADDED'"
            ))
            .await
    };
    let audits = added().await;
    let response = requester
        .visit(
            "POST",
            &format!("/requests/{id}/attachments"),
            Body::Raw(
                "multipart/form-data; BOUNDARY=\"b\"; x=\"a;b\"".to_owned(),
                body("b", "X-Extra: value\r\n"),
            ),
        )
        .await;
    response.assert_status(303);
    assert_eq!(response.location(), format!("/requests/{id}"));
    let shown = detail(&mut requester, id).await;
    assert_eq!(shown["flash"]["feedback"]["kind"], "success", "{shown}");
    assert_eq!(shown["props"]["request"]["revision"], "2");
    let attachments = shown["props"]["request"]["attachments"].as_array().unwrap();
    assert_eq!(attachments.len(), 1);
    assert_eq!(added().await, audits + 1);
    assert_eq!(
        instance
            .db
            .count("SELECT count(*) FROM file_objects WHERE state = 'LIVE'")
            .await,
        1
    );
    let key = key_of(&instance, attachments[0]["id"].as_str().unwrap()).await;
    assert_eq!(std::fs::read(object_path(&instance, &key)).unwrap(), pdf());
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn downloads_are_private_and_authorized() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let mut other = signed_in(&instance, &web, OTHER).await;
    let mut approver = signed_in(&instance, &web, APPROVER).await;
    let mut administrator = signed_in(&instance, &web, ADMINISTRATOR).await;

    let id = create_request(&mut requester, "Private", "Download").await;
    let second = create_request(&mut requester, "Second", "Other parent").await;
    let content = pdf();
    let attachment = attach(&mut requester, id, r#"Résumé \"final\".pdf"#, &content).await;
    let url = attachment["downloadUrl"].as_str().unwrap().to_owned();
    let attachment_id = attachment["id"].as_str().unwrap().to_owned();

    let response = requester.get(&url).await;
    response.assert_status(200);
    assert_eq!(response.body, content);
    assert_eq!(
        response.header("content-type"),
        Some("application/octet-stream")
    );
    assert_eq!(response.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(response.header("cache-control"), Some("private, no-store"));
    let length = content.len().to_string();
    assert_eq!(response.header("content-length"), Some(length.as_str()));
    let disposition = response.header("content-disposition").unwrap();
    assert!(disposition.starts_with("attachment;"), "{disposition}");
    assert!(disposition.contains("filename=\""), "{disposition}");
    assert!(
        disposition.contains("filename*=UTF-8''R%C3%A9sum%C3%A9%20%22final%22.pdf"),
        "{disposition}"
    );
    assert!(!disposition.contains(&instance.storage.path.display().to_string()));

    // The private storage is not served under any public path.
    let key = key_of(&instance, &attachment_id).await;
    for path in [
        format!("/storage/attachments/{key}"),
        format!("/attachments/{key}"),
        format!("/build/../attachments/{key}"),
    ] {
        let response = requester.get(&path).await;
        assert_eq!(response.status, 404, "{path}");
        assert_ne!(response.body, content);
    }

    // A wrong parent, malformed IDs, another owner, and a draft that an
    // approver can't read are all not found.
    let wrong_parent = format!("/requests/{second}/attachments/{attachment_id}");
    requester.get(&wrong_parent).await.assert_status(404);
    requester
        .get(&format!("/requests/{id}/attachments/0"))
        .await
        .assert_status(404);
    requester
        .get(&format!("/requests/{id}/attachments/abc"))
        .await
        .assert_status(404);
    other.get(&url).await.assert_status(404);
    approver.get(&url).await.assert_status(404);

    // Users who can read a submitted request may download its attachments. Only
    // the owner of a draft may upload or remove attachments.
    let revision = detail(&mut requester, id).await["props"]["request"]["revision"]
        .as_str()
        .unwrap()
        .to_owned();
    for (client, status) in [(&mut approver, 403), (&mut administrator, 403)] {
        let response = upload(client, id, &revision, "a.pdf", "application/pdf", &pdf()).await;
        assert_eq!(response.status, status);
        let response = mutate(client, "DELETE", &url, json!({ "revision": revision })).await;
        assert_eq!(response.status, status);
    }
    let response = upload(
        &mut other,
        id,
        &revision,
        "a.pdf",
        "application/pdf",
        &pdf(),
    )
    .await;
    response.assert_status(404);
    mutate(&mut other, "DELETE", &url, json!({ "revision": revision }))
        .await
        .assert_status(404);

    mutate(
        &mut requester,
        "POST",
        &format!("/requests/{id}/submit"),
        json!({ "revision": revision }),
    )
    .await
    .assert_status(303);
    approver.get(&url).await.assert_status(200);
    administrator.get(&url).await.assert_status(200);
    other.get(&url).await.assert_status(404);

    // A submitted request accepts no attachment change.
    let revision = (revision.parse::<i64>().unwrap() + 1).to_string();
    let response = upload(
        &mut requester,
        id,
        &revision,
        "late.pdf",
        "application/pdf",
        &pdf(),
    )
    .await;
    response.assert_status(303);
    assert_eq!(
        feedback(&mut requester, &format!("/requests/{id}")).await["kind"],
        "conflict"
    );
    let response = mutate(
        &mut requester,
        "DELETE",
        &url,
        json!({ "revision": revision }),
    )
    .await;
    response.assert_status(303);
    assert_eq!(
        feedback(&mut requester, &format!("/requests/{id}")).await["kind"],
        "conflict"
    );
    assert_eq!(objects(&instance).len(), 1);

    // Missing storage must result in the specified error rather than an empty
    // download.
    std::fs::remove_file(object_path(&instance, &key)).unwrap();
    let response = requester.get(&url).await;
    response.assert_status(503);
    assert_ne!(
        response.header("content-type"),
        Some("application/octet-stream")
    );
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_storage_and_final_checks_leave_recoverable_staging_objects() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let id = create_request(&mut requester, "Failures", "Storage").await;

    // A stale revision is refused before any storage work.
    let response = upload(&mut requester, id, "7", "a.pdf", "application/pdf", &pdf()).await;
    response.assert_status(303);
    assert_eq!(
        feedback(&mut requester, &format!("/requests/{id}")).await["kind"],
        "conflict"
    );
    assert_eq!(
        instance.db.count("SELECT count(*) FROM file_objects").await,
        0
    );
    assert!(objects(&instance).is_empty());

    // A storage write failure returns 503 and keeps a committed staging row.
    let attachments_dir = instance.storage.path.join("attachments");
    let _ = std::fs::remove_dir_all(&attachments_dir);
    std::fs::write(&attachments_dir, b"not a directory").unwrap();
    let response = upload(&mut requester, id, "1", "a.pdf", "application/pdf", &pdf()).await;
    response.assert_status(503);
    assert_eq!(
        instance
            .db
            .count("SELECT count(*) FROM file_objects WHERE state = 'STAGING' AND cleanup_after > now() + interval '59 minutes'")
            .await,
        1
    );
    assert_eq!(
        instance.db.count("SELECT count(*) FROM attachments").await,
        0
    );
    assert_eq!(revision_of(&instance, id).await, 1);
    std::fs::remove_file(&attachments_dir).unwrap();

    // A final check that fails after the file write rolls back the
    // metadata, keeps the written object as staging, and returns conflict.
    instance
        .db
        .execute(&format!(
            "CREATE FUNCTION bump_request() RETURNS trigger LANGUAGE plpgsql AS $$
             BEGIN UPDATE requests SET revision = revision + 1 WHERE id = {id}; RETURN NEW; END $$;
             CREATE TRIGGER bump_request AFTER INSERT ON file_objects
             FOR EACH ROW EXECUTE FUNCTION bump_request();"
        ))
        .await;
    let response = upload(
        &mut requester,
        id,
        "1",
        "late.pdf",
        "application/pdf",
        &pdf(),
    )
    .await;
    response.assert_status(303);
    assert_eq!(
        feedback(&mut requester, &format!("/requests/{id}")).await["kind"],
        "conflict"
    );
    instance
        .db
        .execute("DROP TRIGGER bump_request ON file_objects; DROP FUNCTION bump_request();")
        .await;
    assert_eq!(
        instance.db.count("SELECT count(*) FROM attachments").await,
        0
    );
    assert_eq!(
        objects(&instance).len(),
        1,
        "the written object remains for cleanup"
    );
    assert_eq!(
        instance
            .db
            .count("SELECT count(*) FROM file_objects WHERE state = 'STAGING'")
            .await,
        2
    );
    assert_eq!(
        instance
            .db
            .count(&format!(
                "SELECT count(*) FROM audit_records WHERE request_id = {id} AND operation = 'ATTACHMENT_ADDED'"
            ))
            .await,
        0
    );

    // Cleanup leaves staging objects alone until their deadline, then
    // removes the written file and both registry rows.
    let output = instance.run_ok(&["reference:cleanup-attachments"]).await;
    assert!(!output.is_empty());
    assert_eq!(
        instance.db.count("SELECT count(*) FROM file_objects").await,
        2
    );
    assert_eq!(objects(&instance).len(), 1);
    instance
        .db
        .execute("UPDATE file_objects SET cleanup_after = now() - interval '1 second'")
        .await;
    instance.run_ok(&["reference:cleanup-attachments"]).await;
    assert_eq!(
        instance.db.count("SELECT count(*) FROM file_objects").await,
        0
    );
    assert!(objects(&instance).is_empty());
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn removal_and_cleanup_keep_storage_recoverable() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let id = create_request(&mut requester, "Removal", "Cleanup").await;

    // A normal removal deletes the metadata and the physical file.
    let first = attach(&mut requester, id, "first.pdf", &pdf()).await;
    let url = first["downloadUrl"].as_str().unwrap().to_owned();
    let revision = revision_of(&instance, id).await.to_string();
    let response = mutate(
        &mut requester,
        "DELETE",
        &url,
        json!({ "revision": revision }),
    )
    .await;
    response.assert_status(303);
    let shown = detail(&mut requester, id).await;
    assert_eq!(shown["flash"]["feedback"]["kind"], "success");
    assert_eq!(shown["props"]["request"]["attachments"], json!([]));
    assert!(objects(&instance).is_empty());
    assert_eq!(
        instance.db.count("SELECT count(*) FROM file_objects").await,
        0
    );
    assert_eq!(
        instance
            .db
            .count(&format!(
                "SELECT count(*) FROM audit_records WHERE request_id = {id} AND operation = 'ATTACHMENT_REMOVED'"
            ))
            .await,
        1
    );
    requester.get(&url).await.assert_status(404);
    // Attempting to remove the attachment again returns a not-found response.
    let revision = revision_of(&instance, id).await.to_string();
    mutate(
        &mut requester,
        "DELETE",
        &url,
        json!({ "revision": revision }),
    )
    .await
    .assert_status(404);

    // A stale removal changes nothing.
    let second = attach(&mut requester, id, "second.pdf", &pdf()).await;
    let url = second["downloadUrl"].as_str().unwrap().to_owned();
    let key = key_of(&instance, second["id"].as_str().unwrap()).await;
    let response = mutate(&mut requester, "DELETE", &url, json!({ "revision": "1" })).await;
    response.assert_status(303);
    assert_eq!(
        feedback(&mut requester, &format!("/requests/{id}")).await["kind"],
        "conflict"
    );
    requester.get(&url).await.assert_status(200);

    // A committed removal whose physical deletion fails is inaccessible at
    // once and keeps a pending registry row for cleanup.
    let path = object_path(&instance, &key);
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("blocker"), b"x").unwrap();
    let revision = revision_of(&instance, id).await.to_string();
    mutate(
        &mut requester,
        "DELETE",
        &url,
        json!({ "revision": revision }),
    )
    .await
    .assert_status(303);
    requester.get(&url).await.assert_status(404);
    assert_eq!(
        instance.db.count("SELECT count(*) FROM attachments").await,
        0
    );
    assert_eq!(
        instance
            .db
            .count("SELECT count(*) FROM file_objects WHERE state = 'DELETE_PENDING' AND cleanup_after > now() + interval '4 minutes'")
            .await,
        1
    );

    // A due deletion that still fails is deferred by five minutes.
    instance
        .db
        .execute("UPDATE file_objects SET cleanup_after = now() - interval '1 second'")
        .await;
    // The scan reports the deferred item instead of claiming success.
    let output = instance.run(&["reference:cleanup-attachments"]).await;
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8_lossy(&output.stderr).into_owned()
        + &String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains("1 deferred with STORAGE_UNAVAILABLE"),
        "{text}"
    );
    assert_eq!(
        instance
            .db
            .count("SELECT count(*) FROM file_objects WHERE state = 'DELETE_PENDING' AND cleanup_after > now() + interval '4 minutes'")
            .await,
        1
    );

    // Once storage recovers, the next due run deletes the object.
    std::fs::remove_dir_all(&path).unwrap();
    std::fs::write(&path, pdf()).unwrap();
    instance
        .db
        .execute("UPDATE file_objects SET cleanup_after = now() - interval '1 second'")
        .await;
    instance.run_ok(&["reference:cleanup-attachments"]).await;
    assert_eq!(
        instance.db.count("SELECT count(*) FROM file_objects").await,
        0
    );
    assert!(!path.exists());
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn cleanup_skips_live_referenced_and_locked_objects() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let id = create_request(&mut requester, "Cleanup", "Protection").await;
    let live = attach(&mut requester, id, "live.pdf", &pdf()).await;
    let live_key = key_of(&instance, live["id"].as_str().unwrap()).await;

    // An object referenced by attachment metadata is never deleted, even if
    // its registry row looks due.
    let referenced = attach(&mut requester, id, "referenced.pdf", &pdf()).await;
    let referenced_key = key_of(&instance, referenced["id"].as_str().unwrap()).await;
    instance
        .db
        .execute(&format!(
            "UPDATE file_objects SET state = 'STAGING', cleanup_after = now() - interval '1 hour'
             WHERE storage_key = '{referenced_key}'"
        ))
        .await;

    // Cleanup skips an expired staging object when an active upload holds a
    // lock on its database row.
    let locked_key = "00000000-0000-4000-8000-000000000001";
    let missing_key = "00000000-0000-4000-8000-000000000002";
    std::fs::write(object_path(&instance, locked_key), pdf()).unwrap();
    instance
        .db
        .execute(&format!(
            "INSERT INTO file_objects (storage_key, state, created_at, cleanup_after) VALUES
             ('{locked_key}', 'STAGING', now() - interval '2 hours', now() - interval '1 hour'),
             ('{missing_key}', 'DELETE_PENDING', now(), now() - interval '1 second')"
        ))
        .await;
    // An unregistered file is left for an operator.
    let stray = object_path(&instance, "00000000-0000-4000-8000-000000000003");
    std::fs::write(&stray, b"stray").unwrap();

    let mut holder = instance.db.connection().await;
    let transaction = holder.transaction().await.unwrap();
    transaction
        .execute(
            &format!("SELECT 1 FROM file_objects WHERE storage_key = '{locked_key}' FOR UPDATE"),
            &[],
        )
        .await
        .unwrap();

    let started = std::time::Instant::now();
    instance.run_ok(&["reference:cleanup-attachments"]).await;
    assert!(
        started.elapsed() < std::time::Duration::from_secs(30),
        "cleanup did not wait"
    );
    // The missing file is treated as already deleted. The locked object remains
    // unchanged.
    let remaining: Vec<String> = instance
        .db
        .rows("SELECT storage_key::text FROM file_objects ORDER BY storage_key")
        .await
        .iter()
        .map(|row| row.get(0))
        .collect();
    let mut expected = vec![
        live_key.clone(),
        referenced_key.clone(),
        locked_key.to_owned(),
    ];
    expected.sort();
    assert_eq!(remaining, expected);
    assert!(object_path(&instance, locked_key).exists());
    transaction.rollback().await.unwrap();

    instance.run_ok(&["reference:cleanup-attachments"]).await;
    assert!(!object_path(&instance, locked_key).exists());
    assert!(object_path(&instance, &live_key).exists());
    assert!(object_path(&instance, &referenced_key).exists());
    assert!(stray.exists());
    requester
        .get(live["downloadUrl"].as_str().unwrap())
        .await
        .assert_status(200);
    requester
        .get(referenced["downloadUrl"].as_str().unwrap())
        .await
        .assert_status(200);
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn attachments_are_listed_in_creation_order() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let id = create_request(&mut requester, "Order", "Listing").await;
    let a = attach(&mut requester, id, "a.pdf", &pdf()).await;
    let b = attach(&mut requester, id, "b.pdf", &pdf()).await;
    let c = attach(&mut requester, id, "c.pdf", &pdf()).await;
    let ids = |shown: &Value| -> Vec<String> {
        shown["props"]["request"]["attachments"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let (a, b, c) = (
        a["id"].as_str().unwrap().to_owned(),
        b["id"].as_str().unwrap().to_owned(),
        c["id"].as_str().unwrap().to_owned(),
    );

    // Entries are ordered by creation time, with the earliest first. Entries
    // with identical creation times are ordered by ID.
    instance
        .db
        .execute(&format!(
            "UPDATE attachments SET created_at = '2026-01-01T00:00:00Z' WHERE id IN ({a}, {b});
             UPDATE attachments SET created_at = '2025-12-31T00:00:00Z' WHERE id = {c};"
        ))
        .await;
    assert_eq!(
        ids(&detail(&mut requester, id).await),
        vec![c.clone(), a.clone(), b.clone()]
    );
    instance
        .db
        .execute("UPDATE attachments SET created_at = '2026-01-01T00:00:00Z'")
        .await;
    assert_eq!(ids(&detail(&mut requester, id).await), vec![a, b, c]);
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_upload_and_a_submission_with_one_revision_have_one_winner() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let mut other_tab = signed_in(&instance, &web, REQUESTER).await;

    for round in 0..5 {
        let id = create_request(&mut requester, &format!("Upload race {round}"), "Race").await;
        let content = pdf();
        let submit_path = format!("/requests/{id}/submit");
        let (uploaded, submitted) = tokio::join!(
            upload(
                &mut requester,
                id,
                "1",
                "race.pdf",
                "application/pdf",
                &content
            ),
            mutate(
                &mut other_tab,
                "POST",
                &submit_path,
                json!({ "revision": "1" })
            ),
        );
        uploaded.assert_status(303);
        submitted.assert_status(303);
        let status = instance
            .db
            .text(&format!("SELECT status FROM requests WHERE id = {id}"))
            .await
            .unwrap();
        let attachments = instance
            .db
            .count(&format!(
                "SELECT count(*) FROM attachments WHERE request_id = {id}"
            ))
            .await;
        assert_eq!(
            revision_of(&instance, id).await,
            2,
            "exactly one mutation won"
        );
        if status == "SUBMITTED" {
            assert_eq!(attachments, 0, "a submitted request gained no attachment");
        } else {
            assert_eq!(status, "DRAFT");
            assert_eq!(attachments, 1);
        }
        assert_eq!(
            instance
                .db
                .count(&format!(
                    "SELECT count(*) FROM audit_records WHERE request_id = {id}
                       AND operation IN ('ATTACHMENT_ADDED', 'REQUEST_SUBMITTED')"
                ))
                .await,
            1
        );
    }
    // Only committed attachments are in the LIVE state. Objects from
    // unsuccessful uploads remain in the STAGING state.
    assert_eq!(
        instance
            .db
            .count("SELECT count(*) FROM file_objects WHERE state = 'LIVE'")
            .await,
        instance.db.count("SELECT count(*) FROM attachments").await
    );
    web.stop().await;
}

/// The business rows and registry entries that a rejected upload must leave
/// unchanged.
async fn upload_state(instance: &Instance) -> String {
    instance
        .db
        .text(
            "SELECT json_build_array(
                 (SELECT coalesce(json_agg(r ORDER BY r.id), '[]') FROM requests r),
                 (SELECT coalesce(json_agg(t ORDER BY t.id), '[]') FROM attachments t),
                 (SELECT coalesce(json_agg(f ORDER BY f.storage_key), '[]') FROM file_objects f),
                 (SELECT coalesce(json_agg(a ORDER BY a.id), '[]') FROM audit_records a),
                 (SELECT coalesce(json_agg(n ORDER BY n.id), '[]') FROM notification_intents n)
             )::text",
        )
        .await
        .unwrap()
}

/// Send multipart parts to the attachment route of a request.
async fn upload_parts(client: &mut HttpClient, id: i64, parts: Vec<Part>) -> support::Response {
    client
        .visit(
            "POST",
            &format!("/requests/{id}/attachments"),
            Body::Multipart(parts),
        )
        .await
}

/// A text part with arbitrary bytes, such as a value that isn't UTF-8.
fn raw_text_part(name: &str, bytes: &[u8]) -> Part {
    Part {
        name: name.to_owned(),
        filename: None,
        content_type: None,
        bytes: bytes.to_vec(),
    }
}

/// Verify that the latest attachment of a request has the expected stored
/// name everywhere it appears, and that its download is intact.
async fn assert_stored_name(
    instance: &Instance,
    client: &mut HttpClient,
    id: i64,
    response: &support::Response,
    revision: i64,
    name: &str,
    encoded: Option<&str>,
) {
    response.assert_status(303);
    assert_eq!(response.location(), format!("/requests/{id}"));
    let shown = detail(client, id).await;
    assert_eq!(shown["flash"]["feedback"]["kind"], "success", "{shown}");
    assert_eq!(
        shown["flash"]["feedback"]["message"],
        "The attachment was added."
    );
    assert_eq!(revision_of(instance, id).await, revision + 1);
    let attachment = shown["props"]["request"]["attachments"]
        .as_array()
        .unwrap()
        .last()
        .cloned()
        .unwrap();
    assert_eq!(attachment["name"], name);
    let attachment_id = attachment["id"].as_str().unwrap().to_owned();
    let row = instance
        .db
        .rows(&format!(
            "SELECT original_name, storage_key::text, size_bytes FROM attachments
             WHERE id = {attachment_id}"
        ))
        .await;
    assert_eq!(row[0].get::<_, String>(0), name);
    let key: String = row[0].get(1);
    assert_eq!(row[0].get::<_, i64>(2), i64::try_from(pdf().len()).unwrap());
    assert!(!key.contains(name) && !name.contains(&key));
    assert_eq!(std::fs::read(object_path(instance, &key)).unwrap(), pdf());
    assert_eq!(
        instance
            .db
            .text(&format!(
                "SELECT changes->>'name' FROM audit_records
                 WHERE request_id = {id} AND operation = 'ATTACHMENT_ADDED'
                   AND changes->>'attachmentId' = '{attachment_id}'"
            ))
            .await
            .unwrap(),
        name
    );

    let download = client
        .get(attachment["downloadUrl"].as_str().unwrap())
        .await;
    download.assert_status(200);
    assert_eq!(download.body, pdf());
    assert_eq!(
        download.header("content-type"),
        Some("application/octet-stream")
    );
    assert_eq!(download.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(download.header("cache-control"), Some("private, no-store"));
    let length = pdf().len().to_string();
    assert_eq!(download.header("content-length"), Some(length.as_str()));
    let disposition = download.header("content-disposition").unwrap();
    assert!(disposition.starts_with("attachment;"), "{disposition}");
    match encoded {
        Some(encoded) => assert!(
            disposition.contains(&format!("filename*=UTF-8''{encoded}")),
            "{disposition}"
        ),
        None => assert_eq!(disposition, format!("attachment; filename=\"{name}\"")),
    }
    assert!(!disposition.contains(&key));
}

#[tokio::test(flavor = "multi_thread")]
async fn browser_filenames_are_preserved_without_percent_decoding() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let id = create_request(&mut requester, "Names", "Original filenames").await;
    detail(&mut requester, id).await;

    // A browser replaces each double quote in the filename parameter with
    // %22 and sends the original name as a text field.
    let long = format!("\"{}\".pdf", "a".repeat(249));
    assert_eq!(long.chars().count(), 255);
    let long_encoded = long.replace('"', "%22");
    let cases: Vec<(&str, Option<&str>, &str, &str)> = vec![
        (
            "report%222026%22.pdf",
            Some("report\"2026\".pdf"),
            "report\"2026\".pdf",
            "report%222026%22.pdf",
        ),
        (
            "report%222026%22.pdf",
            Some("report%222026%22.pdf"),
            "report%222026%22.pdf",
            "report%25222026%2522.pdf",
        ),
        (
            "Résumé%22.pdf",
            Some("Résumé\".pdf"),
            "Résumé\".pdf",
            "R%C3%A9sum%C3%A9%22.pdf",
        ),
        (
            "report%222026%22.pdf",
            None,
            "report%222026%22.pdf",
            "report%25222026%2522.pdf",
        ),
        (
            r#"Résumé \"final\".pdf"#,
            None,
            "Résumé \"final\".pdf",
            "R%C3%A9sum%C3%A9%20%22final%22.pdf",
        ),
        (&long_encoded, Some(&long), &long, &long_encoded),
    ];
    for (filename, original, stored, encoded) in cases {
        let revision = revision_of(&instance, id).await;
        let mut parts = vec![
            Part::file("file", filename, "application/pdf", &pdf()),
            Part::text("revision", &revision.to_string()),
        ];
        if let Some(original) = original {
            parts.push(Part::text("originalName", original));
        }
        let response = upload_parts(&mut requester, id, parts).await;
        assert_stored_name(
            &instance,
            &mut requester,
            id,
            &response,
            revision,
            stored,
            Some(encoded),
        )
        .await;
    }
    let names: Vec<String> = detail(&mut requester, id).await["props"]["request"]["attachments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names[0], "report\"2026\".pdf");
    assert_eq!(names[1], "report%222026%22.pdf");
    assert_ne!(names[0], names[1]);
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_original_filenames_leave_no_attachment_changes() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let id = create_request(&mut requester, "Names", "Invalid originals").await;
    detail(&mut requester, id).await;
    let revision = revision_of(&instance, id).await.to_string();
    let file = |filename: &str| Part::file("file", filename, "application/pdf", &pdf());

    let too_long = "a".repeat(252) + ".pdf";
    let mut cases: Vec<Vec<Part>> = vec![
        vec![file("report.pdf"), Part::text("originalName", "other.pdf")],
        vec![
            file("report.pdf"),
            Part::text("originalName", "report.pdf"),
            Part::text("originalName", "report.pdf"),
        ],
        vec![
            file("report.pdf"),
            Part::text("originalName", "report.pdf"),
            Part::text("originalName", "other.pdf"),
        ],
        vec![
            file("report.pdf"),
            Part::file("originalName", "report.pdf", "text/plain", b"report.pdf"),
        ],
        vec![
            file("report.pdf"),
            raw_text_part("originalName", b"report\xff.pdf"),
        ],
        vec![file(&too_long), Part::text("originalName", &too_long)],
    ];
    for original in [
        "", ".", "..", "a\0.pdf", "a\r.pdf", "a\n.pdf", "a\t.pdf", "a/b.pdf", "a\\b.pdf",
    ] {
        cases.push(vec![
            file("report.pdf"),
            Part::text("originalName", original),
        ]);
    }
    // The existing extension, signature, and size checks still apply to a
    // consistent original name.
    cases.push(vec![
        Part::file("file", "image.gif", "image/gif", b"GIF89a"),
        Part::text("originalName", "image.gif"),
    ]);
    cases.push(vec![
        Part::file("file", "image.png", "image/png", &pdf()),
        Part::text("originalName", "image.png"),
    ]);
    cases.push(vec![
        Part::file("file", "empty.pdf", "application/pdf", b""),
        Part::text("originalName", "empty.pdf"),
    ]);
    let mut largest = pdf();
    largest.resize(10 * 1024 * 1024 + 1, b' ');
    cases.push(vec![
        Part::file("file", "large.pdf", "application/pdf", &largest),
        Part::text("originalName", "large.pdf"),
    ]);

    let before = (upload_state(&instance).await, objects(&instance));
    for (index, mut parts) in cases.into_iter().enumerate() {
        parts.push(Part::text("revision", &revision));
        let response = upload_parts(&mut requester, id, parts).await;
        response.assert_status(303);
        assert_eq!(response.location(), format!("/requests/{id}"), "{index}");
        let shown = detail(&mut requester, id).await;
        assert!(
            shown["props"]["errors"]["file"].is_string(),
            "{index}: {shown}"
        );
        assert!(shown["flash"]["feedback"].is_null(), "{index}: {shown}");
        assert_eq!(
            (upload_state(&instance).await, objects(&instance)),
            before,
            "{index}"
        );
    }

    // A direct upload without the field keeps its parsed filename.
    let response = upload_parts(
        &mut requester,
        id,
        vec![file("direct.pdf"), Part::text("revision", &revision)],
    )
    .await;
    assert_stored_name(
        &instance,
        &mut requester,
        id,
        &response,
        revision.parse().unwrap(),
        "direct.pdf",
        None,
    )
    .await;
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn malformed_disposition_does_not_create_an_attachment() {
    let instance = deployment().await;
    let web = instance.web().await;
    let mut requester = signed_in(&instance, &web, REQUESTER).await;
    let id = create_request(&mut requester, "Files", "Dispositions").await;
    detail(&mut requester, id).await;

    let body = |headers: &str| {
        let mut body = format!(
            "--b\r\nContent-Disposition: form-data; name=\"revision\"\r\n\r\n1\r\n\
             --b\r\n{headers}Content-Type: application/pdf\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(&pdf());
        body.extend_from_slice(b"\r\n--b--\r\n");
        body
    };
    let disposition = |value: &str| format!("Content-Disposition: {value}\r\n");
    let mut cases: Vec<String> = [
        r#"form-data; name="file"; name="other"; filename="report.pdf""#,
        r#"form-data; name="file"; NAME="file"; filename="report.pdf""#,
        r#"form-data; name="file"; filename="first.pdf"; FILENAME="second.pdf""#,
        r#"form-data; name="file"; filename="first.pdf"; filename="first.pdf""#,
        r#"form-data; name="file"; filename="report.pdf"#,
        r#"form-data; name="file"; filename="report.pdf"extra"#,
        r#"form-data; name="file"; filename="report.pdf"; bad"#,
        r#"form-data; name="file"; filename=report file.pdf"#,
        r#"form-data; name="file"; filename="report.pdf"; x=1; X=2"#,
        r#"form-data; name="file"; filename="report.pdf\"#,
        r#"form-data; filename="report.pdf""#,
    ]
    .iter()
    .map(|value| disposition(value))
    .collect();
    let valid = r#"form-data; name="file"; filename="report.pdf""#;
    cases.push(disposition(valid) + &disposition(valid));
    cases
        .push(disposition(valid) + &disposition(r#"form-data; name="file"; filename="other.pdf""#));
    cases.push(disposition(valid) + &format!("content-disposition: {valid}\r\n"));
    cases.push(String::new());

    let before = (upload_state(&instance).await, objects(&instance));
    for headers in &cases {
        let response = requester
            .visit(
                "POST",
                &format!("/requests/{id}/attachments"),
                Body::Raw("multipart/form-data; boundary=b".to_owned(), body(headers)),
            )
            .await;
        let message = file_error(&mut requester, id, &response).await;
        assert!(!message.is_empty(), "{headers:?}");
        let shown = detail(&mut requester, id).await;
        assert!(shown["flash"]["feedback"].is_null(), "{headers:?}: {shown}");
        assert_eq!(shown["props"]["request"]["attachments"], json!([]));
        assert_eq!(
            (upload_state(&instance).await, objects(&instance)),
            before,
            "{headers:?}"
        );
    }

    // A valid quoted filename is stored under the same conditions.
    let response = requester
        .visit(
            "POST",
            &format!("/requests/{id}/attachments"),
            Body::Raw(
                "multipart/form-data; boundary=b".to_owned(),
                body(&disposition(
                    r#"form-data; name="file"; filename="a \"b\"; c.pdf""#,
                )),
            ),
        )
        .await;
    assert_stored_name(
        &instance,
        &mut requester,
        id,
        &response,
        1,
        "a \"b\"; c.pdf",
        Some("a%20%22b%22%3B%20c.pdf"),
    )
    .await;
    web.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn detail_and_edit_reads_use_one_request_snapshot() {
    for page in ["Requests/Show", "Requests/Edit"] {
        let instance = deployment().await;
        let web = instance.web().await;
        let mut requester = signed_in(&instance, &web, REQUESTER).await;
        let owner = instance.user_id(REQUESTER).await;
        let id = create_request(&mut requester, "Snapshot", "Attachments").await;
        let first = attach(&mut requester, id, "first.pdf", &pdf()).await;
        let second = attach(&mut requester, id, "second.pdf", &pdf()).await;
        let path = if page == "Requests/Edit" {
            format!("/requests/{id}/edit")
        } else {
            format!("/requests/{id}")
        };
        let view = |response: &support::Response| {
            response.assert_status(200);
            let shown = response.page();
            assert_eq!(shown["component"], page, "{shown}");
            let request = &shown["props"]["request"];
            let attachments: Vec<(String, String)> = request["attachments"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| {
                    (
                        item["id"].as_str().unwrap().to_owned(),
                        item["name"].as_str().unwrap().to_owned(),
                    )
                })
                .collect();
            (
                request["revision"].as_str().unwrap().to_owned(),
                request["status"].as_str().unwrap().to_owned(),
                attachments,
            )
        };
        let entry = |item: &Value| {
            (
                item["id"].as_str().unwrap().to_owned(),
                item["name"].as_str().unwrap().to_owned(),
            )
        };
        let initial = view(&requester.visit("GET", &path, Body::Empty).await);
        assert_eq!(
            initial,
            (
                "3".to_owned(),
                "DRAFT".to_owned(),
                vec![entry(&first), entry(&second)]
            )
        );
        let removed = second["id"].as_str().unwrap().to_owned();

        // Hold the attachment table so that the page waits after it has read
        // the request, then remove an attachment as the application would.
        let holder = instance.db.connection().await;
        holder
            .batch_execute("BEGIN; LOCK TABLE attachments IN ACCESS EXCLUSIVE MODE")
            .await
            .unwrap();
        let (response, ()) = tokio::join!(requester.visit("GET", &path, Body::Empty), async {
            let waiting = support::eventually(std::time::Duration::from_secs(10), || async {
                instance
                    .db
                    .count(
                        "SELECT count(*) FROM pg_locks l
                         JOIN pg_stat_activity a ON a.pid = l.pid
                         WHERE l.locktype = 'relation' AND NOT l.granted
                           AND l.relation = 'attachments'::regclass
                           AND a.wait_event_type = 'Lock'
                           AND a.query ILIKE '%FROM attachments WHERE request_id%'",
                    )
                    .await
                    == 1
            })
            .await;
            // Commit and release the lock even when the wait failed, so that
            // the held page finishes.
            holder
                .batch_execute(&format!(
                    "WITH removed AS (
                         DELETE FROM attachments WHERE id = {removed}
                         RETURNING storage_key, original_name, media_type, size_bytes
                     ), objects AS (
                         UPDATE file_objects
                         SET state = 'DELETE_PENDING', cleanup_after = statement_timestamp()
                         WHERE storage_key = (SELECT storage_key FROM removed)
                     ), request AS (
                         UPDATE requests
                         SET revision = revision + 1, updated_at = statement_timestamp()
                         WHERE id = {id}
                         RETURNING revision
                     )
                     INSERT INTO audit_records
                         (request_id, actor_id, operation, occurred_at, revision,
                          from_status, to_status, changes)
                     SELECT {id}, {owner}, 'ATTACHMENT_REMOVED', statement_timestamp(),
                            request.revision, 'DRAFT', 'DRAFT',
                            jsonb_build_object(
                                'attachmentId', '{removed}',
                                'name', removed.original_name,
                                'mediaType', removed.media_type,
                                'size', removed.size_bytes)
                     FROM removed, request;
                     COMMIT"
                ))
                .await
                .unwrap();
            assert!(waiting, "the attachment read did not wait for the lock");
        });
        drop(holder);
        let committed = (upload_state(&instance).await, objects(&instance));

        // The held page describes the state before the change.
        assert_eq!(view(&response), initial);
        assert_eq!(
            instance
                .db
                .text("SELECT string_agg(state, ',' ORDER BY state) FROM file_objects")
                .await,
            Some("DELETE_PENDING,LIVE".to_owned())
        );
        assert_eq!(committed.1.len(), 2, "no physical deletion");

        // A new page describes the state after the change.
        let fresh = view(&requester.visit("GET", &path, Body::Empty).await);
        assert_eq!(
            fresh,
            ("4".to_owned(), "DRAFT".to_owned(), vec![entry(&first)])
        );
        assert_eq!(
            (upload_state(&instance).await, objects(&instance)),
            committed
        );
        web.stop().await;
    }
}
