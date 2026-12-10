// readiness.rs: Startup, command, and web readiness checks.
//
// Description:
// Validates the application settings and the ingress trust registration in
// every process. The long-lived web, worker, and scheduler roles also check
// database access, the applied migrations, the account invariants of the
// mode, and the private storage directories before they start. The
// reference:check command runs the same complete check, and the web health
// route checks database and private storage access on each call.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use laravel::db;

use super::accounts;
use crate::config::{Settings, settings};

/// The application and framework migrations required for an up-to-date
/// database.
pub const MIGRATIONS: [&str; 9] = [
    "0001_01_01_000000_create_sessions_table",
    "0001_01_01_000001_create_cache_table",
    "0001_01_01_000002_create_jobs_table",
    "2026_12_09_000001_create_users_table",
    "2026_12_09_000002_create_requests_table",
    "2026_12_09_000003_create_file_objects_table",
    "2026_12_09_000004_create_attachments_table",
    "2026_12_09_000005_create_audit_records_table",
    "2026_12_09_000006_create_notification_intents_table",
];

/// The role assigned to the process at startup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProcessRole {
    Web,
    Worker,
    Scheduler,
    Command,
}

impl ProcessRole {
    /// Classify the process by its first command-line argument.
    pub fn from_args(mut args: impl Iterator<Item = String>) -> Self {
        match args.next().as_deref() {
            None | Some("serve") => Self::Web,
            Some("queue:work") => Self::Worker,
            Some("schedule:work") => Self::Scheduler,
            Some(_) => Self::Command,
        }
    }

    /// Whether the role is a long-lived process that requires full readiness.
    #[must_use]
    pub const fn is_long_lived(&self) -> bool {
        matches!(self, Self::Web | Self::Worker | Self::Scheduler)
    }
}

/// Check the readiness that the process role requires before it runs.
///
/// # Errors
///
/// Fails with a safe diagnostic, which stops the process with a nonzero exit
/// status.
pub async fn verify_process(role: ProcessRole) -> laravel::Result<()> {
    let settings = if role.is_long_lived() {
        check_all().await?
    } else {
        check_configuration()?
    };
    // Build the deployment TLS transport once without connecting, so that
    // invalid TLS parameters stop the process instead of every delivery.
    if let Some(smtp) = &settings.smtp {
        crate::mail::SmtpTransport::new(smtp)
            .map_err(|_| laravel::Error::msg("The SMTP TLS parameters are invalid."))?;
    }
    Ok(())
}

/// Validate the settings and the ingress trust registration.
///
/// # Errors
///
/// Fails with a safe diagnostic.
pub fn check_configuration() -> laravel::Result<Settings> {
    let settings = settings()?;
    if let Some(problem) = crate::http::middleware::ingress_trust_error() {
        return Err(laravel::Error::msg(problem));
    }
    Ok(settings)
}

/// Run every readiness check: settings, ingress trust, database access,
/// migrations, account invariants, and private storage.
///
/// # Errors
///
/// Fails with a safe diagnostic that names the first failed check.
pub async fn check_all() -> laravel::Result<Settings> {
    let settings = check_configuration()?;
    check_database().await?;
    check_migrations().await?;
    accounts::check_invariants(settings.mode).await?;
    check_storage(&settings).await?;
    Ok(settings)
}

/// Verify that the database responds to a query.
///
/// # Errors
///
/// Fails with a safe diagnostic without the connection URL.
pub async fn check_database() -> laravel::Result<()> {
    match db::query!("SELECT 1").scalar::<i32>().await {
        Ok(Some(1)) => Ok(()),
        Ok(_) => Err(laravel::Error::msg(
            "the database returned an unexpected answer",
        )),
        Err(error) => {
            tracing::warn!(error.category = "DATABASE_UNAVAILABLE", %error, "The database check failed");
            Err(laravel::Error::msg("the database is not reachable"))
        }
    }
}

/// Check that every expected migration has run.
///
/// # Errors
///
/// Fails when a migration is pending.
pub async fn check_migrations() -> laravel::Result<()> {
    let table = db::query!("SELECT to_regclass('migrations') IS NOT NULL")
        .scalar::<bool>()
        .await?
        .unwrap_or(false);
    if !table {
        return Err(laravel::Error::msg("the database migrations have not run"));
    }
    let names: Vec<&str> = MIGRATIONS.to_vec();
    let applied = db::query!(
        "SELECT count(DISTINCT migration) FROM migrations WHERE migration IN ({...names})"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0);
    if applied != MIGRATIONS.len() as i64 {
        return Err(laravel::Error::msg(
            "the database migrations are not current",
        ));
    }
    Ok(())
}

/// Check that the private directories are usable.
///
/// # Errors
///
/// Fails with a safe diagnostic without the path.
pub async fn check_storage(settings: &Settings) -> laravel::Result<()> {
    let public = laravel::config().app.public_path("");
    check_storage_paths(
        &public,
        &settings.private_storage_root,
        settings.mail_capture_root.as_deref(),
    )
    .await?;

    probe(&settings.private_storage_root)
        .await
        .map_err(|_| laravel::Error::msg("the private attachment storage is not usable"))?;
    if let Some(root) = &settings.mail_capture_root {
        probe(root)
            .await
            .map_err(|_| laravel::Error::msg("the demo mail capture storage is not usable"))?;
    }
    Ok(())
}

/// Resolve existing path components before checking a storage directory that
/// may not have been created yet.
async fn resolved_path(path: &Path) -> std::io::Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut candidate = absolute.as_path();
    let mut suffix = Vec::new();
    loop {
        match tokio::fs::symlink_metadata(candidate).await {
            Ok(_) => {
                let mut resolved = tokio::fs::canonicalize(candidate).await?;
                for component in suffix.iter().rev() {
                    resolved.push(component);
                }
                return Ok(resolved);
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let name = candidate.file_name().ok_or_else(|| {
                    std::io::Error::other("the directory path could not be resolved")
                })?;
                suffix.push(name.to_os_string());
                candidate = candidate.parent().ok_or_else(|| {
                    std::io::Error::other("the directory path could not be resolved")
                })?;
            }
            Err(error) => return Err(error),
        }
    }
}

/// Ensure that private storage remains separate after symbolic links are
/// resolved, before any readiness probe creates or writes a file.
async fn check_storage_paths(
    public_root: &Path,
    private_root: &Path,
    capture_root: Option<&Path>,
) -> laravel::Result<()> {
    let public = resolved_path(public_root)
        .await
        .map_err(|_| laravel::Error::msg("the public asset directory could not be resolved"))?;
    let private = resolved_path(private_root)
        .await
        .map_err(|_| laravel::Error::msg("the private attachment storage is not usable"))?;
    if private.starts_with(&public) {
        return Err(laravel::Error::msg(
            "REFERENCE_PRIVATE_STORAGE_ROOT must not be inside the public asset directory.",
        ));
    }
    if let Some(root) = capture_root {
        let capture = resolved_path(root)
            .await
            .map_err(|_| laravel::Error::msg("the demo mail capture storage is not usable"))?;
        if capture.starts_with(&public) {
            return Err(laravel::Error::msg(
                "REFERENCE_MAIL_CAPTURE_ROOT must not be inside the public asset directory.",
            ));
        }
        if capture.starts_with(&private) || private.starts_with(&capture) {
            return Err(laravel::Error::msg(
                "REFERENCE_MAIL_CAPTURE_ROOT must be separate from the attachment storage.",
            ));
        }
    }
    Ok(())
}

async fn probe(root: &Path) -> std::io::Result<()> {
    tokio::fs::create_dir_all(root).await?;
    let probe = root.join(format!(".readiness-{}", laravel::str::uuid().hyphenated()));
    tokio::fs::write(&probe, b"ok").await?;
    tokio::fs::remove_file(&probe).await
}

/// Check what the web health route reports: settings, database, and private
/// storage.
///
/// # Errors
///
/// Fails when the web process can't serve requests.
pub async fn check_web() -> laravel::Result<()> {
    let settings = check_configuration()?;
    check_database().await?;
    check_storage(&settings).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn role(args: &[&str]) -> ProcessRole {
        ProcessRole::from_args(args.iter().map(|arg| (*arg).to_owned()))
    }

    #[test]
    fn classifies_process_roles() {
        assert_eq!(role(&[]), ProcessRole::Web);
        assert_eq!(role(&["serve"]), ProcessRole::Web);
        assert_eq!(role(&["queue:work"]), ProcessRole::Worker);
        assert_eq!(role(&["schedule:work"]), ProcessRole::Scheduler);
        assert_eq!(role(&["migrate"]), ProcessRole::Command);
        assert_eq!(role(&["reference:check"]), ProcessRole::Command);
    }

    #[test]
    fn expected_migrations_match_the_migration_directory() {
        let mut files: Vec<String> =
            std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/database/migrations"))
                .unwrap()
                .map(|entry| {
                    entry
                        .unwrap()
                        .file_name()
                        .to_string_lossy()
                        .trim_end_matches(".rs")
                        .to_owned()
                })
                .collect();
        files.sort();
        assert_eq!(files, MIGRATIONS.map(str::to_owned).to_vec());
    }

    /// Every entry below a directory, with symbolic link targets, without
    /// following links.
    fn tree(root: &Path) -> Vec<(PathBuf, Option<PathBuf>)> {
        let mut entries = Vec::new();
        let mut pending = vec![root.to_path_buf()];
        while let Some(directory) = pending.pop() {
            for entry in std::fs::read_dir(&directory).unwrap() {
                let path = entry.unwrap().path();
                let metadata = std::fs::symlink_metadata(&path).unwrap();
                if metadata.file_type().is_symlink() {
                    entries.push((path.clone(), Some(std::fs::read_link(&path).unwrap())));
                } else {
                    if metadata.is_dir() {
                        pending.push(path.clone());
                    }
                    entries.push((path, None));
                }
            }
        }
        entries.sort();
        entries
    }

    /// A directory that is removed when the test ends, even after a failure.
    struct Fixture(PathBuf);

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn storage_paths_resolve_symbolic_links_before_probing() {
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join(format!(
            "reference-readiness-{}",
            laravel::str::uuid().hyphenated()
        ));
        let fixture = Fixture(root.clone());
        for directory in ["public", "private/child", "capture"] {
            tokio::fs::create_dir_all(root.join(directory))
                .await
                .unwrap();
        }
        symlink(root.join("public"), root.join("alias-public")).unwrap();
        symlink(root.join("private"), root.join("alias-private")).unwrap();
        symlink(root.join("private"), root.join("separate-link")).unwrap();
        symlink(root.join("absent"), root.join("dangling")).unwrap();
        symlink(root.join("loop"), root.join("loop")).unwrap();

        let inside_public =
            "REFERENCE_PRIVATE_STORAGE_ROOT must not be inside the public asset directory.";
        let capture_public =
            "REFERENCE_MAIL_CAPTURE_ROOT must not be inside the public asset directory.";
        let overlapping =
            "REFERENCE_MAIL_CAPTURE_ROOT must be separate from the attachment storage.";
        let unusable = "the private attachment storage is not usable";
        // The case name, the public, private, and capture roots, and the
        // expected diagnostic.
        type Case<'a> = (&'a str, &'a str, &'a str, Option<&'a str>, Option<&'a str>);
        let cases: [Case<'_>; 13] = [
            ("A", "public", "private", Some("capture"), None),
            ("B", "public", "alias-public", None, Some(inside_public)),
            (
                "C",
                "public",
                "alias-public/missing/child",
                None,
                Some(inside_public),
            ),
            (
                "D",
                "public",
                "private",
                Some("alias-public"),
                Some(capture_public),
            ),
            (
                "E",
                "public",
                "private",
                Some("alias-private"),
                Some(overlapping),
            ),
            (
                "F",
                "public",
                "alias-private/child",
                Some("private"),
                Some(overlapping),
            ),
            (
                "G",
                "public",
                "private",
                Some("alias-private/missing"),
                Some(overlapping),
            ),
            (
                "H",
                "alias-public",
                "public/child",
                None,
                Some(inside_public),
            ),
            ("I", "public", "separate-link", Some("capture"), None),
            ("J", "public", "new-private/a", Some("new-capture/b"), None),
            ("K", "new-public", "private", None, None),
            ("L", "public", "dangling", None, Some(unusable)),
            ("M", "public", "loop", None, Some(unusable)),
        ];
        // Each pair of configured strings differs, so a lexical comparison
        // alone would accept every case.
        let before = tree(&root);
        for (case, public, private, capture, expected) in cases {
            let capture = capture.map(|capture| root.join(capture));
            let result =
                check_storage_paths(&root.join(public), &root.join(private), capture.as_deref())
                    .await;
            match expected {
                None => assert!(result.is_ok(), "{case}: {result:?}"),
                Some(message) => {
                    let error = result.expect_err(case).to_string();
                    assert_eq!(error, message, "{case}");
                    assert!(!error.contains(&root.display().to_string()), "{case}");
                }
            }
            assert_eq!(tree(&root), before, "{case} changed the filesystem");
        }
        assert!(!root.join("new-private").exists());
        assert!(!root.join("public/child").exists());

        drop(fixture);
        assert!(!root.exists());
    }
}
