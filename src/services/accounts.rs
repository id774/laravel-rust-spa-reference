// accounts.rs: Demo and deployment account provisioning and invariants.
//
// Description:
// Provisions the fixed demo identities in demo mode and individual
// non-demo accounts in deployment mode. Provisioning never updates an
// existing account. An existing demo account that doesn't match its expected
// identity, role, marker, and password fails with a safe diagnostic. The
// account invariant check enforces the mode boundary for startup and the
// readiness command.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::db;
use laravel::hash::{self, Password, PasswordHash};

use crate::config::Mode;
use crate::models::Role;

/// The public password of every demo identity.
pub const DEMO_PASSWORD: &str = "ReferenceDemo123!";

/// The fixed demo identities, as email, display name, and role.
pub const DEMO_IDENTITIES: [(&str, &str, Role); 3] = [
    ("requester@example.test", "Demo Requester", Role::Requester),
    ("approver@example.test", "Demo Approver", Role::Approver),
    (
        "administrator@example.test",
        "Demo Administrator",
        Role::Administrator,
    ),
];

/// Whether an email address is one of the reserved demo identifiers.
#[must_use]
pub fn is_reserved(email: &str) -> bool {
    DEMO_IDENTITIES
        .iter()
        .any(|(reserved, _, _)| *reserved == email)
}

/// Normalize an email address by trimming surrounding whitespace and
/// lowercasing ASCII letters.
#[must_use]
pub fn normalize_email(email: &str) -> String {
    email.trim().to_ascii_lowercase()
}

/// Whether a normalized address is a supported ASCII email address.
#[must_use]
pub fn valid_email(email: &str) -> bool {
    if email.is_empty() || email.len() > 254 || !email.bytes().all(|byte| byte.is_ascii_graphic()) {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    let labels_valid = domain.split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    });
    !local.is_empty()
        && local.len() <= 64
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && !local.contains(['(', ')', '<', '>', ',', ';', ':', '\\', '"', '[', ']', '@'])
        && domain.contains('.')
        && labels_valid
}

/// The counts that demo provisioning reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SeedReport {
    pub created: u64,
    pub verified: u64,
}

#[derive(Clone, Debug, db::FromRow)]
struct ExistingAccount {
    name: String,
    role: Role,
    is_demo: bool,
    password: PasswordHash,
}

/// Provision the fixed demo identities. Existing identities must match.
///
/// # Errors
///
/// Fails outside demo mode, when the database holds a non-demo account, or
/// when an existing demo identity doesn't match its expected definition.
pub async fn seed_demo(mode: Mode) -> laravel::Result<SeedReport> {
    if !mode.is_demo() {
        return Err(laravel::Error::msg(
            "reference:seed-demo is only available in demo mode",
        ));
    }

    let non_demo = db::query!("SELECT count(*) FROM users WHERE NOT is_demo")
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
    if non_demo > 0 {
        return Err(laravel::Error::msg(
            "the database contains non-demo accounts, so it is not a demo database",
        ));
    }

    let mut report = SeedReport::default();
    for (email, name, role) in DEMO_IDENTITIES {
        let existing: Option<ExistingAccount> =
            db::query!("SELECT name, role, is_demo, password FROM users WHERE email = {email}")
                .select_one_as()
                .await?;
        match existing {
            Some(account) => {
                let password = Password::from(DEMO_PASSWORD);
                let matches = account.name == name
                    && account.role == role
                    && account.is_demo
                    && hash::check(&password, &account.password).await;
                if !matches {
                    return Err(laravel::Error::msg(format!(
                        "the existing demo account {email} does not match its expected identity, role, \
                         marker, or password"
                    )));
                }
                report.verified += 1;
            }
            None => {
                let password = hash::make(&Password::from(DEMO_PASSWORD)).await?;
                insert(email, name, role, &password, true).await?;
                report.created += 1;
            }
        }
    }

    Ok(report)
}

/// The validated input of a deployment account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewAccount {
    pub email: String,
    pub name: String,
    pub role: Role,
}

/// Validate the input of a deployment account.
///
/// # Errors
///
/// Returns every safe validation message.
pub fn validate_new_account(
    email: &str,
    name: &str,
    role: &str,
    password: &str,
) -> Result<NewAccount, Vec<String>> {
    let mut problems = Vec::new();

    let email = normalize_email(email);
    if !valid_email(&email) {
        problems.push(
            "The email must be a valid ASCII email address of at most 254 characters.".to_owned(),
        );
    } else if is_reserved(&email) {
        problems.push("The email is a reserved demo identifier.".to_owned());
    }

    let name = name.trim().to_owned();
    let name_length = name.chars().count();
    if !(1..=100).contains(&name_length) || name.chars().any(char::is_control) {
        problems
            .push("The name must have 1 to 100 characters without control characters.".to_owned());
    }

    let role = Role::parse(role);
    if role.is_none() {
        problems.push("The role must be REQUESTER, APPROVER, or ADMINISTRATOR.".to_owned());
    }

    if !(12..=72).contains(&password.len()) {
        problems.push(
            "The password must contain between 12 and 72 bytes when encoded in UTF-8.".to_owned(),
        );
    }

    match role {
        Some(role) if problems.is_empty() => Ok(NewAccount { email, name, role }),
        _ => Err(problems),
    }
}

/// Provision one non-demo account. Returns its ID.
///
/// # Errors
///
/// Fails in demo mode, when the address is already used, or when the
/// account can't be stored.
pub async fn create_user(mode: Mode, account: &NewAccount, password: &str) -> laravel::Result<i64> {
    if mode.is_demo() {
        return Err(laravel::Error::msg(
            "reference:create-user is only available in deployment mode",
        ));
    }
    let hash = hash::make(&Password::from(password)).await?;

    match insert(&account.email, &account.name, account.role, &hash, false).await {
        Err(error) if db::is_unique_violation(&error) => Err(laravel::Error::msg(
            "an account with this email address already exists",
        )),
        result => result,
    }
}

async fn insert(
    email: &str,
    name: &str,
    role: Role,
    password: &PasswordHash,
    is_demo: bool,
) -> laravel::Result<i64> {
    let role = role.as_str();
    db::query!(
        "INSERT INTO users (email, name, password, role, is_demo, created_at, updated_at)
         VALUES ({email}, {name}, {password}, {role}, {is_demo}, clock_timestamp(), clock_timestamp())
         RETURNING id"
    )
    .insert_returning_id()
    .await?
    .ok_or_else(|| laravel::Error::msg("the new account has no ID"))
}

#[derive(Clone, Copy, Debug, Default, db::FromRow)]
struct AccountCounts {
    requesters: i64,
    approvers: i64,
    administrators: i64,
    wrong_marker: i64,
    reserved: i64,
}

/// Check the account invariants of the mode.
///
/// # Errors
///
/// Fails with a safe diagnostic that lists each violated invariant.
pub async fn check_invariants(mode: Mode) -> laravel::Result<()> {
    let demo = mode.is_demo();
    let reserved: Vec<&str> = DEMO_IDENTITIES.iter().map(|(email, _, _)| *email).collect();
    let counts: AccountCounts = db::query!(
        "SELECT
             count(*) FILTER (WHERE role = 'REQUESTER') AS requesters,
             count(*) FILTER (WHERE role = 'APPROVER') AS approvers,
             count(*) FILTER (WHERE role = 'ADMINISTRATOR') AS administrators,
             count(*) FILTER (WHERE is_demo <> {demo}) AS wrong_marker,
             count(*) FILTER (WHERE email IN ({...reserved})) AS reserved
         FROM users"
    )
    .select_one_as()
    .await?
    .unwrap_or_default();

    let mut problems = Vec::new();
    if counts.requesters < 1 || counts.approvers < 1 || counts.administrators < 1 {
        problems.push("at least one account for each role is required");
    }
    if counts.wrong_marker > 0 {
        problems.push(if demo {
            "the demo database contains non-demo accounts"
        } else {
            "the deployment database contains demo accounts"
        });
    }
    if !demo && counts.reserved > 0 {
        problems.push("the deployment database contains reserved demo identifiers");
    }

    if problems.is_empty() {
        Ok(())
    } else {
        Err(laravel::Error::msg(format!(
            "the account invariants are not satisfied: {}",
            problems.join("; ")
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_validates_addresses() {
        assert_eq!(
            normalize_email("  Someone@Example.COM "),
            "someone@example.com"
        );
        assert!(valid_email("someone@example.com"));
        assert!(!valid_email("someone"));
        assert!(!valid_email("some one@example.com"));
        assert!(!valid_email("someone@example"));
        assert!(!valid_email("sómeone@example.com"));
        assert!(!valid_email(&format!("{}@example.com", "a".repeat(250))));
    }

    #[test]
    fn validates_new_accounts() {
        let account = validate_new_account(
            " Op@Example.org ",
            " Operator ",
            "APPROVER",
            "a long password",
        )
        .unwrap();
        assert_eq!(account.email, "op@example.org");
        assert_eq!(account.name, "Operator");
        assert_eq!(account.role, Role::Approver);

        assert!(
            validate_new_account(
                "approver@example.test",
                "Name",
                "APPROVER",
                "a long password"
            )
            .is_err()
        );
        assert!(
            validate_new_account("op@example.org", " ", "APPROVER", "a long password").is_err()
        );
        assert!(
            validate_new_account("op@example.org", "Name", "OWNER", "a long password").is_err()
        );
        assert!(validate_new_account("op@example.org", "Name", "APPROVER", "short").is_err());
        assert!(
            validate_new_account("op@example.org", "Name", "APPROVER", &"x".repeat(73)).is_err()
        );
    }
}
