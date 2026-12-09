// reference.rs: Application-owned configuration section and validated settings.
//
// Description:
// Reads APP_MODE and the REFERENCE_ variables through a Laravel Rust
// configuration section and validates them into typed settings. Validation
// produces safe diagnostics that name the offending setting without printing
// secret values or connection URLs.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use std::net::IpAddr;
use std::path::{Component, Path, PathBuf};

use laravel::config::Section;
use url::Url;

/// Application-owned settings and the original deployment URL input.
#[derive(Clone, Section)]
pub struct Reference {
    /// The runtime mode, either `deployment` or `demo`.
    #[env("APP_MODE", default = "deployment")]
    pub mode: String,

    // The framework removes trailing slashes before exposing its effective URL.
    #[env("APP_URL")]
    app_url: Option<String>,

    /// The absolute private directory that holds attachment objects.
    #[env("REFERENCE_PRIVATE_STORAGE_ROOT")]
    pub private_storage_root: Option<String>,

    /// The private directory that holds captured demo email.
    #[env("REFERENCE_MAIL_CAPTURE_ROOT")]
    pub mail_capture_root: Option<String>,

    /// The SMTP server host for deployment delivery.
    #[env("REFERENCE_SMTP_HOST")]
    pub smtp_host: Option<String>,

    /// The SMTP server port for deployment delivery.
    #[env("REFERENCE_SMTP_PORT")]
    pub smtp_port: Option<String>,

    /// The SMTP TLS mode, either `starttls` or `implicit`.
    #[env("REFERENCE_SMTP_TLS")]
    pub smtp_tls: Option<String>,

    /// The optional SMTP user name.
    #[env("REFERENCE_SMTP_USERNAME")]
    pub smtp_username: Option<String>,

    /// The optional SMTP password.
    #[env("REFERENCE_SMTP_PASSWORD")]
    pub smtp_password: Option<String>,

    /// The waiting period before a submitted request receives a reminder.
    #[env("REFERENCE_REMINDER_AFTER_SECONDS")]
    pub reminder_after_seconds: Option<String>,

    /// The comma-separated ingress peer addresses that deployment trusts.
    #[env("REFERENCE_TRUSTED_PROXIES")]
    pub trusted_proxies: Option<String>,
}

/// The runtime mode of every process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Demo,
    Deployment,
}

impl Mode {
    /// Whether accounts in this mode carry the demo marker.
    #[must_use]
    pub const fn is_demo(self) -> bool {
        matches!(self, Self::Demo)
    }

    /// The configuration value that selects this mode.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Demo => "demo",
            Self::Deployment => "deployment",
        }
    }
}

/// How the SMTP transport establishes TLS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmtpTls {
    StartTls,
    Implicit,
}

/// The validated SMTP settings for deployment delivery.
#[derive(Clone)]
pub struct SmtpSettings {
    pub host: String,
    pub port: u16,
    pub tls: SmtpTls,
    pub credentials: Option<(String, String)>,
}

impl std::fmt::Debug for SmtpSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SmtpSettings")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("tls", &self.tls)
            .field(
                "credentials",
                &self.credentials.as_ref().map(|_| "configured"),
            )
            .finish()
    }
}

/// The validated application settings.
#[derive(Clone, Debug)]
pub struct Settings {
    pub mode: Mode,
    pub private_storage_root: PathBuf,
    pub mail_capture_root: Option<PathBuf>,
    pub smtp: Option<SmtpSettings>,
    pub reminder_after_seconds: i64,
    /// The normalized ingress peer addresses. The list is empty in demo mode.
    pub trusted_proxies: Vec<IpAddr>,
}

/// Validate the application-owned configuration of the running application.
///
/// # Errors
///
/// Fails with a safe diagnostic that lists every invalid setting.
pub fn settings() -> laravel::Result<Settings> {
    validate_config(&laravel::config())
}

/// Validate the application-owned configuration of a framework
/// configuration, such as the one that middleware registration receives.
///
/// # Errors
///
/// Fails with a safe diagnostic that lists every invalid setting.
pub fn validate_config(config: &laravel::config::Config) -> laravel::Result<Settings> {
    let public_root = config.app.public_path("");
    let framework = Framework {
        mailer: config.mail.default.clone(),
        session_database: matches!(
            config.session.driver,
            laravel::config::session::Driver::Database
        ),
        session_encrypted: config.session.encrypt,
        session_secure: config.session.secure,
        cache: config.cache.default.clone(),
        queue: config.queue.default.clone(),
        url: config.app.url.clone(),
    };

    validate(config.section::<Reference>(), &framework, &public_root)
}

/// The framework settings that the configuration contract fixes.
#[derive(Clone, Debug)]
struct Framework {
    mailer: String,
    session_database: bool,
    session_encrypted: bool,
    session_secure: Option<bool>,
    cache: String,
    queue: String,
    url: String,
}

fn is_canonical_https_origin(input: &str) -> bool {
    Url::parse(input).is_ok_and(|parsed| {
        parsed.scheme() == "https"
            && parsed.has_host()
            && parsed.username().is_empty()
            && parsed.password().is_none()
            && parsed.path() == "/"
            && parsed.query().is_none()
            && parsed.fragment().is_none()
            && parsed.origin().ascii_serialization() == input
    })
}

fn check_framework(
    mode: Mode,
    app_url: Option<&str>,
    framework: &Framework,
    problems: &mut Vec<String>,
) {
    let mailer = match mode {
        Mode::Demo => "capture",
        Mode::Deployment => "smtp",
    };
    if framework.mailer != mailer {
        problems.push(format!("MAIL_MAILER must be `{mailer}` in this mode."));
    }
    if !framework.session_database {
        problems.push("SESSION_DRIVER must be `database`.".to_owned());
    }
    if !framework.session_encrypted {
        problems.push("SESSION_ENCRYPT must be enabled.".to_owned());
    }
    if framework.cache != "database" {
        problems.push("CACHE_STORE must be `database`.".to_owned());
    }
    if framework.queue != "database" {
        problems.push("QUEUE_CONNECTION must be `database`.".to_owned());
    }
    if mode == Mode::Deployment {
        if app_url != Some(framework.url.as_str()) || !is_canonical_https_origin(&framework.url) {
            problems
                .push("APP_URL must be a canonical HTTPS origin in deployment mode.".to_owned());
        }
        if framework.session_secure != Some(true) {
            problems.push("SESSION_SECURE_COOKIE must be enabled in deployment mode.".to_owned());
        }
    }
}

fn validate(
    reference: &Reference,
    framework: &Framework,
    public_root: &Path,
) -> laravel::Result<Settings> {
    let mut problems = Vec::new();

    let mode = match reference.mode.as_str() {
        "demo" => Mode::Demo,
        "deployment" => Mode::Deployment,
        _ => {
            problems.push("APP_MODE must be `deployment` or `demo`.".to_owned());
            Mode::Deployment
        }
    };

    let private_storage_root = match present(reference.private_storage_root.as_deref()) {
        Some(root) => {
            let path = PathBuf::from(root);
            if !is_absolute_plain(&path) {
                problems.push(
                    "REFERENCE_PRIVATE_STORAGE_ROOT must be an absolute directory path.".to_owned(),
                );
            } else if path.starts_with(public_root) {
                problems.push(
                    "REFERENCE_PRIVATE_STORAGE_ROOT must not be inside the public asset directory."
                        .to_owned(),
                );
            }
            path
        }
        None => {
            problems.push("REFERENCE_PRIVATE_STORAGE_ROOT is required.".to_owned());
            PathBuf::new()
        }
    };

    let mail_capture_root = present(reference.mail_capture_root.as_deref()).map(PathBuf::from);
    match (mode, &mail_capture_root) {
        (Mode::Demo, None) => {
            problems.push("REFERENCE_MAIL_CAPTURE_ROOT is required in demo mode.".to_owned())
        }
        (Mode::Demo, Some(root)) => {
            if !is_absolute_plain(root) {
                problems.push(
                    "REFERENCE_MAIL_CAPTURE_ROOT must be an absolute directory path.".to_owned(),
                );
            } else if root.starts_with(&private_storage_root)
                || private_storage_root.starts_with(root)
            {
                problems.push(
                    "REFERENCE_MAIL_CAPTURE_ROOT must be separate from the attachment storage."
                        .to_owned(),
                );
            } else if root.starts_with(public_root) {
                problems.push(
                    "REFERENCE_MAIL_CAPTURE_ROOT must not be inside the public asset directory."
                        .to_owned(),
                );
            }
        }
        (Mode::Deployment, Some(_)) => {
            problems.push("REFERENCE_MAIL_CAPTURE_ROOT is only supported in demo mode.".to_owned());
        }
        (Mode::Deployment, None) => {}
    }

    let username = present(reference.smtp_username.as_deref());
    let password = present(reference.smtp_password.as_deref());
    let credentials = match (username, password) {
        (Some(username), Some(password)) => Some((username.to_owned(), password.to_owned())),
        (None, None) => None,
        _ => {
            problems.push(
                "REFERENCE_SMTP_USERNAME and REFERENCE_SMTP_PASSWORD must be supplied together."
                    .to_owned(),
            );
            None
        }
    };

    let smtp = match mode {
        Mode::Demo => {
            if credentials.is_some() || username.is_some() || password.is_some() {
                problems.push("SMTP credentials must not be configured in demo mode.".to_owned());
            }
            None
        }
        Mode::Deployment => smtp_settings(reference, credentials, &mut problems),
    };

    let reminder_after_seconds = match present(reference.reminder_after_seconds.as_deref()) {
        None => match mode {
            Mode::Demo => 60,
            Mode::Deployment => 86_400,
        },
        Some(value) => match value.parse::<i64>() {
            Ok(seconds) if seconds > 0 && is_plain_digits(value) => seconds,
            _ => {
                problems.push(
                    "REFERENCE_REMINDER_AFTER_SECONDS must be a positive integer.".to_owned(),
                );
                1
            }
        },
    };

    let trusted_proxies =
        trusted_proxies(mode, reference.trusted_proxies.as_deref(), &mut problems);
    check_framework(mode, reference.app_url.as_deref(), framework, &mut problems);

    if !problems.is_empty() {
        return Err(laravel::Error::msg(format!(
            "the application configuration is invalid:\n  - {}",
            problems.join("\n  - ")
        )));
    }

    Ok(Settings {
        mode,
        private_storage_root,
        mail_capture_root: if mode.is_demo() {
            mail_capture_root
        } else {
            None
        },
        smtp,
        reminder_after_seconds,
        trusted_proxies,
    })
}

/// Validate the trusted ingress peers. Deployment requires one or more literal
/// IP addresses, and demo mode accepts only an unset or blank value.
fn trusted_proxies(mode: Mode, value: Option<&str>, problems: &mut Vec<String>) -> Vec<IpAddr> {
    let value = value.unwrap_or_default();

    if mode.is_demo() {
        if !value.trim().is_empty() {
            problems
                .push("REFERENCE_TRUSTED_PROXIES must be unset or empty in demo mode.".to_owned());
        }
        return Vec::new();
    }

    if value.trim().is_empty() {
        problems.push("REFERENCE_TRUSTED_PROXIES is required in deployment mode.".to_owned());
        return Vec::new();
    }

    let mut addresses: Vec<IpAddr> = Vec::new();
    let mut invalid = false;
    for entry in value.split(',').map(str::trim) {
        match parse_peer_address(entry) {
            Some(address) => {
                if !addresses.contains(&address) {
                    addresses.push(address);
                }
            }
            None => invalid = true,
        }
    }

    if invalid {
        problems.push(
            "REFERENCE_TRUSTED_PROXIES must list literal IPv4 or IPv6 ingress addresses separated by commas, \
             without empty entries, wildcards, ranges, host names, ports, or unspecified addresses."
                .to_owned(),
        );
    }
    addresses
}

/// Parse one literal peer address. Only the plain textual forms of IPv4 and
/// IPv6 addresses are accepted, so a CIDR range, a port, a bracketed address,
/// a zone index, or a host name is rejected.
fn parse_peer_address(entry: &str) -> Option<IpAddr> {
    let plain = !entry.is_empty()
        && entry
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b'.' || byte == b':');
    if !plain {
        return None;
    }
    let address = entry.parse::<IpAddr>().ok()?.to_canonical();
    if address.is_unspecified() {
        return None;
    }
    Some(address)
}

fn smtp_settings(
    reference: &Reference,
    credentials: Option<(String, String)>,
    problems: &mut Vec<String>,
) -> Option<SmtpSettings> {
    let host = present(reference.smtp_host.as_deref());
    if host.is_none() {
        problems.push("REFERENCE_SMTP_HOST is required in deployment mode.".to_owned());
    }
    let port = match present(reference.smtp_port.as_deref()) {
        Some(port) => match port.parse::<u16>() {
            Ok(port) if port > 0 && is_plain_digits(&port.to_string()) => Some(port),
            _ => {
                problems.push("REFERENCE_SMTP_PORT must be a TCP port number.".to_owned());
                None
            }
        },
        None => {
            problems.push("REFERENCE_SMTP_PORT is required in deployment mode.".to_owned());
            None
        }
    };
    let tls = match present(reference.smtp_tls.as_deref()) {
        Some("starttls") => Some(SmtpTls::StartTls),
        Some("implicit") => Some(SmtpTls::Implicit),
        Some(_) => {
            problems.push("REFERENCE_SMTP_TLS must be `starttls` or `implicit`.".to_owned());
            None
        }
        None => {
            problems.push("REFERENCE_SMTP_TLS is required in deployment mode.".to_owned());
            None
        }
    };

    Some(SmtpSettings {
        host: host?.to_owned(),
        port: port?,
        tls: tls?,
        credentials,
    })
}

fn present(value: Option<&str>) -> Option<&str> {
    value.filter(|value| !value.trim().is_empty())
}

fn is_plain_digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_absolute_plain(path: &Path) -> bool {
    path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, Component::RootDir | Component::Normal(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn framework(reference: &Reference) -> Framework {
        let demo = reference.mode == "demo";
        Framework {
            mailer: if demo { "capture" } else { "smtp" }.to_owned(),
            session_database: true,
            session_encrypted: true,
            session_secure: Some(!demo),
            cache: "database".to_owned(),
            queue: "database".to_owned(),
            url: if demo {
                "http://127.0.0.1:8000"
            } else {
                "https://reference.example.test"
            }
            .to_owned(),
        }
    }

    #[test]
    fn deployment_requires_the_fixed_framework_settings() {
        let deployment = reference("deployment");
        let mut settings = framework(&deployment);
        settings.mailer = "capture".to_owned();
        settings.session_database = false;
        settings.cache = "memory".to_owned();
        settings.queue = "sync".to_owned();
        settings.url = "http://reference.example.test".to_owned();
        settings.session_secure = None;

        let error = validate(&deployment, &settings, Path::new("/app/public"))
            .unwrap_err()
            .to_string();
        for key in [
            "MAIL_MAILER",
            "SESSION_DRIVER",
            "CACHE_STORE",
            "QUEUE_CONNECTION",
            "APP_URL",
            "SESSION_SECURE_COOKIE",
        ] {
            assert!(error.contains(key), "{key} was not reported");
        }
    }

    fn reference(mode: &str) -> Reference {
        Reference {
            mode: mode.to_owned(),
            app_url: Some("https://reference.example.test".to_owned()),
            private_storage_root: Some("/var/lib/reference/private".to_owned()),
            mail_capture_root: None,
            smtp_host: Some("smtp.example.test".to_owned()),
            smtp_port: Some("587".to_owned()),
            smtp_tls: Some("starttls".to_owned()),
            smtp_username: None,
            smtp_password: None,
            reminder_after_seconds: None,
            trusted_proxies: Some("192.0.2.10".to_owned()),
        }
    }

    #[test]
    fn deployment_accepts_only_canonical_https_origins() {
        for url in [
            "https://reference.example.test",
            "https://reference.example.test:8443",
            "https://[2001:db8::10]:8443",
        ] {
            assert!(is_canonical_https_origin(url));
        }
        for url in [
            "http://reference.example.test",
            "https://reference.example.test/path",
            "https://reference.example.test?x=1",
            "https://reference.example.test#fragment",
            "https://user:validation-only@reference.example.test",
            "https://",
            "https://reference.example.test:99999",
            "https://reference.example.test/",
            " https://reference.example.test",
            "https://reference.example.test:443",
        ] {
            assert!(!is_canonical_https_origin(url));
        }
    }

    #[test]
    fn deployment_defaults_to_a_one_day_reminder() {
        let deployment = reference("deployment");
        let settings = validate(
            &deployment,
            &framework(&deployment),
            Path::new("/app/public"),
        )
        .unwrap();

        assert_eq!(settings.mode, Mode::Deployment);
        assert_eq!(settings.reminder_after_seconds, 86_400);
        assert_eq!(settings.smtp.unwrap().tls, SmtpTls::StartTls);
    }

    #[test]
    fn demo_requires_a_capture_directory_and_defaults_to_sixty_seconds() {
        let mut demo = reference("demo");
        demo.trusted_proxies = None;
        assert!(validate(&demo, &framework(&demo), Path::new("/app/public")).is_err());

        demo.mail_capture_root = Some("/var/lib/reference/capture".to_owned());
        let settings = validate(&demo, &framework(&demo), Path::new("/app/public")).unwrap();
        assert_eq!(settings.reminder_after_seconds, 60);
        assert!(settings.smtp.is_none());
    }

    #[test]
    fn deployment_rejects_missing_smtp_settings_and_half_credentials() {
        let mut deployment = reference("deployment");
        deployment.smtp_host = None;
        deployment.smtp_username = Some("mailer".to_owned());
        let error = validate(
            &deployment,
            &framework(&deployment),
            Path::new("/app/public"),
        )
        .unwrap_err()
        .to_string();

        assert!(error.contains("REFERENCE_SMTP_HOST"));
        assert!(error.contains("supplied together"));
        assert!(!error.contains("mailer"));
    }

    #[test]
    fn unknown_modes_and_relative_paths_are_rejected() {
        let mut invalid = reference("staging");
        invalid.private_storage_root = Some("storage/private".to_owned());
        let error = validate(&invalid, &framework(&invalid), Path::new("/app/public"))
            .unwrap_err()
            .to_string();

        assert!(error.contains("APP_MODE"));
        assert!(error.contains("absolute"));
    }

    #[test]
    fn storage_inside_the_public_directory_is_rejected() {
        let mut invalid = reference("deployment");
        invalid.private_storage_root = Some("/app/public/files".to_owned());

        assert!(validate(&invalid, &framework(&invalid), Path::new("/app/public")).is_err());
    }

    #[test]
    fn deployment_normalizes_trusted_proxies() {
        let mut deployment = reference("deployment");
        deployment.trusted_proxies =
            Some(" 192.0.2.10 , 2001:DB8::1,192.0.2.10,::ffff:192.0.2.11 ".to_owned());
        let settings = validate(
            &deployment,
            &framework(&deployment),
            Path::new("/app/public"),
        )
        .unwrap();

        let expected: Vec<IpAddr> = ["192.0.2.10", "2001:db8::1", "192.0.2.11"]
            .iter()
            .map(|address| address.parse().unwrap())
            .collect();
        assert_eq!(settings.trusted_proxies, expected);
    }

    #[test]
    fn deployment_rejects_missing_or_invalid_trusted_proxies() {
        for value in [
            None,
            Some(""),
            Some("   "),
            Some("192.0.2.10,"),
            Some("192.0.2.10,,192.0.2.11"),
            Some("*"),
            Some("10.0.0.0/8"),
            Some("ingress.example.test"),
            Some("192.0.2.10:443"),
            Some("[2001:db8::1]"),
            Some("192.0.2.300"),
            Some("0.0.0.0"),
            Some("::"),
            Some("::ffff:0.0.0.0"),
            Some("fe80::1%eth0"),
        ] {
            let mut deployment = reference("deployment");
            deployment.trusted_proxies = value.map(str::to_owned);
            let error = validate(
                &deployment,
                &framework(&deployment),
                Path::new("/app/public"),
            )
            .unwrap_err()
            .to_string();

            assert!(
                error.contains("REFERENCE_TRUSTED_PROXIES"),
                "{value:?} was accepted"
            );
        }
    }

    #[test]
    fn demo_uses_an_empty_trust_list_and_rejects_trusted_proxies() {
        let mut demo = reference("demo");
        demo.mail_capture_root = Some("/var/lib/reference/capture".to_owned());
        for value in [None, Some(""), Some("  ")] {
            demo.trusted_proxies = value.map(str::to_owned);
            assert!(
                validate(&demo, &framework(&demo), Path::new("/app/public"))
                    .unwrap()
                    .trusted_proxies
                    .is_empty()
            );
        }

        demo.trusted_proxies = Some("192.0.2.10".to_owned());
        let error = validate(&demo, &framework(&demo), Path::new("/app/public"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("REFERENCE_TRUSTED_PROXIES"));
    }

    #[test]
    fn demo_rejects_smtp_credentials() {
        let mut demo = reference("demo");
        demo.mail_capture_root = Some("/var/lib/reference/capture".to_owned());
        demo.smtp_username = Some("user".to_owned());
        demo.smtp_password = Some("secret".to_owned());

        let error = validate(&demo, &framework(&demo), Path::new("/app/public"))
            .unwrap_err()
            .to_string();
        assert!(!error.contains("secret"));
    }
}
