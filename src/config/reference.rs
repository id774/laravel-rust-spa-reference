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

use std::net::{IpAddr, Ipv4Addr};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use laravel::config::Section;
use laravel::config::app::Environment;
use laravel::cookie::SameSite;
use url::{Host, Url};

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

    // The explicit sender, which is compared with the effective framework
    // sender.
    #[env("MAIL_FROM_ADDRESS")]
    mail_from_address: Option<String>,

    #[env("MAIL_FROM_NAME")]
    mail_from_name: Option<String>,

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
        production: config.app.env == Environment::Production,
        debug: config.app.debug,
        mailer: config.mail.default.clone(),
        session_database: matches!(
            config.session.driver,
            laravel::config::session::Driver::Database
        ),
        session_encrypted: config.session.encrypt,
        session_secure: config.session.secure,
        session_lifetime: *config.session.lifetime,
        session_same_site_lax: matches!(config.session.same_site, SameSite::Lax),
        session_http_only: config.session.http_only,
        session_path: config.session.path.clone(),
        session_domain: config.session.domain.clone(),
        cache: config.cache.default.clone(),
        queue: config.queue.default.clone(),
        url: config.app.url.clone(),
        from_address: config.mail.from.email().to_owned(),
        from_name: config.mail.from.name().map(str::to_owned),
    };

    validate(config.section::<Reference>(), &framework, &public_root)
}

/// The framework settings that the configuration contract fixes.
#[derive(Clone, Debug)]
struct Framework {
    production: bool,
    debug: bool,
    mailer: String,
    session_database: bool,
    session_encrypted: bool,
    session_secure: Option<bool>,
    session_lifetime: Duration,
    session_same_site_lax: bool,
    session_http_only: bool,
    session_path: String,
    session_domain: Option<String>,
    cache: String,
    queue: String,
    url: String,
    from_address: String,
    from_name: Option<String>,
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

fn is_canonical_http_loopback_origin(input: &str) -> bool {
    Url::parse(input).is_ok_and(|parsed| {
        parsed.scheme() == "http"
            && parsed.host() == Some(Host::Ipv4(Ipv4Addr::LOCALHOST))
            && parsed.port() != Some(0)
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
    if !framework.production {
        problems.push("APP_ENV must be production.".to_owned());
    }
    if framework.debug {
        problems.push("APP_DEBUG must be disabled.".to_owned());
    }
    if framework.mailer != mailer {
        problems.push(format!("MAIL_MAILER must be `{mailer}` in this mode."));
    }
    if !framework.session_database {
        problems.push("SESSION_DRIVER must be `database`.".to_owned());
    }
    if !framework.session_encrypted {
        problems.push("SESSION_ENCRYPT must be enabled.".to_owned());
    }
    if framework.session_lifetime != Duration::from_mins(120) {
        problems.push("SESSION_LIFETIME must be 120 minutes.".to_owned());
    }
    if !framework.session_same_site_lax {
        problems.push("SESSION_SAME_SITE must be lax.".to_owned());
    }
    if !framework.session_http_only {
        problems.push("SESSION_HTTP_ONLY must be enabled.".to_owned());
    }
    if framework.session_path != "/" {
        problems.push("SESSION_PATH must be `/`.".to_owned());
    }
    if framework.session_domain.is_some() {
        problems.push("SESSION_DOMAIN must be unset.".to_owned());
    }
    if framework.cache != "database" {
        problems.push("CACHE_STORE must be `database`.".to_owned());
    }
    if framework.queue != "database" {
        problems.push("QUEUE_CONNECTION must be `database`.".to_owned());
    }
    if mode == Mode::Demo {
        if app_url != Some(framework.url.as_str())
            || !is_canonical_http_loopback_origin(&framework.url)
        {
            problems
                .push("APP_URL must be a canonical HTTP loopback origin in demo mode.".to_owned());
        }
        if framework.session_secure != Some(false) {
            problems.push("SESSION_SECURE_COOKIE must be disabled in demo mode.".to_owned());
        }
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

    if mode == Mode::Deployment {
        check_sender(reference, framework, &mut problems);
    }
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
    match host {
        None => problems.push("REFERENCE_SMTP_HOST is required in deployment mode.".to_owned()),
        Some(host) if !is_valid_smtp_host(host) => problems
            .push("REFERENCE_SMTP_HOST must be a valid DNS host name or IP address.".to_owned()),
        Some(_) => {}
    }
    let port = match present(reference.smtp_port.as_deref()) {
        Some(port) => match port.parse::<u16>() {
            Ok(number) if number > 0 && is_plain_digits(port) => Some(number),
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

/// Whether the SMTP host is a plain IP address or an ASCII DNS host name. No
/// name is resolved.
fn is_valid_smtp_host(host: &str) -> bool {
    if host.parse::<IpAddr>().is_ok() {
        return true;
    }
    let name = host.strip_suffix('.').unwrap_or(host);
    if name.is_empty() || name.len() > 253 {
        return false;
    }
    let labels: Vec<&str> = name.split('.').collect();
    let valid_labels = labels.iter().all(|label| {
        let bytes = label.as_bytes();
        (1..=63).contains(&bytes.len())
            && bytes
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
            && bytes[0] != b'-'
            && bytes[bytes.len() - 1] != b'-'
    });
    // A name made only of numeric labels is an invalid IPv4 address rather than
    // a host name.
    valid_labels
        && !labels
            .iter()
            .all(|label| label.bytes().all(|byte| byte.is_ascii_digit()))
}

fn is_valid_sender_address(address: &str) -> bool {
    !address.is_empty()
        && address == address.trim()
        && !address.chars().any(char::is_control)
        && address.parse::<lettre::Address>().is_ok()
}

fn is_valid_sender_name(name: &str) -> bool {
    !name.trim().is_empty() && !name.chars().any(char::is_control)
}

/// Validate the explicit sender and the sender that the framework mailer
/// uses, without printing either.
fn check_sender(reference: &Reference, framework: &Framework, problems: &mut Vec<String>) {
    let explicit = reference.mail_from_address.as_deref();
    if !explicit.is_some_and(is_valid_sender_address)
        || !is_valid_sender_address(&framework.from_address)
    {
        problems.push("MAIL_FROM_ADDRESS must be a valid sender email address.".to_owned());
    }
    let explicit = reference.mail_from_name.as_deref();
    if !explicit.is_some_and(is_valid_sender_name)
        || !framework
            .from_name
            .as_deref()
            .is_some_and(is_valid_sender_name)
    {
        problems.push(
            "MAIL_FROM_NAME must be a nonempty sender name without control characters.".to_owned(),
        );
    }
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
            production: true,
            debug: false,
            mailer: if demo { "capture" } else { "smtp" }.to_owned(),
            session_database: true,
            session_encrypted: true,
            session_secure: Some(!demo),
            session_lifetime: Duration::from_mins(120),
            session_same_site_lax: true,
            session_http_only: true,
            session_path: "/".to_owned(),
            session_domain: None,
            cache: "database".to_owned(),
            queue: "database".to_owned(),
            url: if demo {
                "http://127.0.0.1:8000"
            } else {
                "https://reference.example.test"
            }
            .to_owned(),
            from_address: "reference@example.test".to_owned(),
            from_name: Some("Reference Application".to_owned()),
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
            app_url: Some(
                if mode == "demo" {
                    "http://127.0.0.1:8000"
                } else {
                    "https://reference.example.test"
                }
                .to_owned(),
            ),
            private_storage_root: Some("/var/lib/reference/private".to_owned()),
            mail_capture_root: None,
            smtp_host: Some("smtp.example.test".to_owned()),
            smtp_port: Some("587".to_owned()),
            smtp_tls: Some("starttls".to_owned()),
            smtp_username: None,
            smtp_password: None,
            mail_from_address: Some("reference@example.test".to_owned()),
            mail_from_name: Some("Reference Application".to_owned()),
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
    fn fixed_environment_and_session_settings_are_required() {
        type Change = fn(&mut Framework);
        let cases: [(&str, Change); 7] = [
            ("APP_ENV must be production.", |settings| {
                settings.production = false;
            }),
            ("APP_DEBUG must be disabled.", |settings| {
                settings.debug = true;
            }),
            ("SESSION_LIFETIME must be 120 minutes.", |settings| {
                settings.session_lifetime = Duration::from_mins(60);
            }),
            ("SESSION_SAME_SITE must be lax.", |settings| {
                settings.session_same_site_lax = false;
            }),
            ("SESSION_HTTP_ONLY must be enabled.", |settings| {
                settings.session_http_only = false;
            }),
            ("SESSION_PATH must be `/`.", |settings| {
                settings.session_path = "/login".to_owned();
            }),
            ("SESSION_DOMAIN must be unset.", |settings| {
                settings.session_domain = Some("example.test".to_owned());
            }),
        ];
        for mode in ["deployment", "demo"] {
            let mut reference = reference(mode);
            if mode == "demo" {
                reference.mail_capture_root = Some("/var/lib/reference/capture".to_owned());
                reference.trusted_proxies = None;
            }
            assert!(
                validate(&reference, &framework(&reference), Path::new("/app/public")).is_ok(),
                "{mode} rejected the valid settings"
            );

            for (diagnostic, change) in cases {
                let mut settings = framework(&reference);
                change(&mut settings);
                let error = validate(&reference, &settings, Path::new("/app/public"))
                    .unwrap_err()
                    .to_string();
                assert!(error.contains(diagnostic), "{mode}: {diagnostic}");
            }

            // An explicitly empty domain is still an explicit domain.
            let mut settings = framework(&reference);
            settings.session_domain = Some(String::new());
            let error = validate(&reference, &settings, Path::new("/app/public"))
                .unwrap_err()
                .to_string();
            assert!(
                error.contains("SESSION_DOMAIN must be unset."),
                "{mode}: empty domain"
            );
        }

        let mut demo = reference("demo");
        demo.mail_capture_root = Some("/var/lib/reference/capture".to_owned());
        demo.trusted_proxies = None;
        for secure in [Some(true), None] {
            let mut settings = framework(&demo);
            settings.session_secure = secure;
            let error = validate(&demo, &settings, Path::new("/app/public"))
                .unwrap_err()
                .to_string();
            assert!(error.contains("SESSION_SECURE_COOKIE must be disabled in demo mode."));
        }
    }

    #[test]
    fn demo_requires_a_canonical_http_loopback_origin() {
        let mut demo = reference("demo");
        demo.mail_capture_root = Some("/var/lib/reference/capture".to_owned());
        demo.trusted_proxies = None;
        for url in [
            "http://127.0.0.1:8000",
            "http://127.0.0.1:49152",
            "http://127.0.0.1:65535",
            "http://127.0.0.1",
        ] {
            assert!(is_canonical_http_loopback_origin(url), "{url} was rejected");
            demo.app_url = Some(url.to_owned());
            let mut settings = framework(&demo);
            settings.url = url.to_owned();
            assert!(validate(&demo, &settings, Path::new("/app/public")).is_ok());
        }
        for url in [
            "http://reference.example.test:8000",
            "http://localhost:8000",
            "http://[::1]:8000",
            "https://127.0.0.1:8000",
            "http://127.0.0.1:8000/path",
            "http://127.0.0.1:8000?x=1",
            "http://127.0.0.1:8000#fragment",
            "http://user:validation-only@127.0.0.1:8000",
            "http://127.0.0.1:8000/",
            "http://127.0.0.1:0",
            "http://127.0.0.1:80",
            "http://127.0.0.1:65536",
        ] {
            assert!(
                !is_canonical_http_loopback_origin(url),
                "{url} was accepted"
            );
        }

        // The framework removes a trailing slash, so the original input is
        // compared with the effective URL.
        demo.app_url = Some("http://127.0.0.1:8000/".to_owned());
        let error = validate(&demo, &framework(&demo), Path::new("/app/public"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("APP_URL must be a canonical HTTP loopback origin in demo mode."));
    }

    #[test]
    fn deployment_requires_valid_smtp_host_and_sender() {
        let check = |change: &dyn Fn(&mut Reference, &mut Framework)| {
            let mut deployment = reference("deployment");
            let mut settings = framework(&deployment);
            change(&mut deployment, &mut settings);
            validate(&deployment, &settings, Path::new("/app/public"))
                .err()
                .map(|error| error.to_string())
        };
        assert_eq!(check(&|_, _| {}), None);

        let host = "REFERENCE_SMTP_HOST must be a valid DNS host name or IP address.";
        for value in [
            "localhost",
            "smtp.example.test",
            "SMTP.Example.test",
            "smtp.example.test.",
            "mail-1.example.test",
            "127.0.0.1",
            "::1",
            "2001:db8::25",
        ] {
            let error = check(&|reference, _| reference.smtp_host = Some(value.to_owned()));
            assert_eq!(error, None, "{value} was rejected");
        }
        let long_label = format!("{}.example.test", "a".repeat(64));
        let long_name = format!("{}.test", "a.".repeat(125));
        for value in [
            "bad host!",
            "smtp://smtp.example.test",
            "user@smtp.example.test",
            "smtp.example.test/path",
            "smtp.example.test:25",
            "[::1]",
            "smtp..example.test",
            ".smtp.example.test",
            "smtp.example.test..",
            "-smtp.example.test",
            "smtp-.example.test",
            "999.999.999.999",
            "192.0.2",
            "smtp example.test",
            " smtp.example.test",
            "smtp.example.test\n",
            "smtp.\u{e9}xample.test",
            long_label.as_str(),
            long_name.as_str(),
        ] {
            let error = check(&|reference, _| reference.smtp_host = Some(value.to_owned()))
                .unwrap_or_else(|| panic!("{value:?} was accepted"));
            assert!(error.contains(host), "{value:?}: {error}");
            assert!(!error.contains(value.trim()), "the host was printed");
        }
        for value in [None, Some(""), Some("   ")] {
            let error =
                check(&|reference, _| reference.smtp_host = value.map(str::to_owned)).unwrap();
            assert!(error.contains("REFERENCE_SMTP_HOST is required in deployment mode."));
        }

        let port = "REFERENCE_SMTP_PORT must be a TCP port number.";
        for value in ["1", "587", "65535"] {
            let error = check(&|reference, _| reference.smtp_port = Some(value.to_owned()));
            assert_eq!(error, None, "{value} was rejected");
        }
        for value in ["0", "65536", "+1", "-1", " 25", "25 ", "smtp", "2.5"] {
            let error = check(&|reference, _| reference.smtp_port = Some(value.to_owned()))
                .unwrap_or_else(|| panic!("{value:?} was accepted"));
            assert!(error.contains(port), "{value:?}: {error}");
        }

        let address = "MAIL_FROM_ADDRESS must be a valid sender email address.";
        for value in ["reference@example.test", "first.last+tag@mail.example.test"] {
            let error = check(&|reference, settings| {
                reference.mail_from_address = Some(value.to_owned());
                settings.from_address = value.to_owned();
            });
            assert_eq!(error, None, "{value} was rejected");
        }
        for value in [
            "bad address",
            "a@",
            "@example.test",
            "Display <a@example.test>",
            "a@example.test, b@example.test",
            " a@example.test",
            "a@example.test ",
            "a@example.test\r\nBcc: b@example.test",
            "",
            "   ",
        ] {
            let error = check(&|reference, settings| {
                reference.mail_from_address = Some(value.to_owned());
                settings.from_address = value.to_owned();
            })
            .unwrap_or_else(|| panic!("{value:?} was accepted"));
            assert!(error.contains(address), "{value:?}: {error}");
        }
        let error = check(&|reference, _| reference.mail_from_address = None).unwrap();
        assert!(error.contains(address));
        // The effective sender must also be valid.
        let error = check(&|_, settings| settings.from_address = "bad address".to_owned()).unwrap();
        assert!(error.contains(address));

        let name = "MAIL_FROM_NAME must be a nonempty sender name without control characters.";
        for value in ["Reference Application", "R\u{e9}f\u{e9}rence", "A"] {
            let error = check(&|reference, settings| {
                reference.mail_from_name = Some(value.to_owned());
                settings.from_name = Some(value.to_owned());
            });
            assert_eq!(error, None, "{value} was rejected");
        }
        for value in [
            "",
            "   ",
            "Reference\0App",
            "Reference\r\nApp",
            "Reference\tApp",
        ] {
            let error = check(&|reference, settings| {
                reference.mail_from_name = Some(value.to_owned());
                settings.from_name = Some(value.to_owned());
            })
            .unwrap_or_else(|| panic!("{value:?} was accepted"));
            assert!(error.contains(name), "{value:?}: {error}");
        }
        let error = check(&|reference, _| reference.mail_from_name = None).unwrap();
        assert!(error.contains(name));
        let error = check(&|_, settings| settings.from_name = None).unwrap();
        assert!(error.contains(name));

        // The demo keeps its local capture without SMTP sender requirements.
        let mut demo = reference("demo");
        demo.mail_capture_root = Some("/var/lib/reference/capture".to_owned());
        demo.trusted_proxies = None;
        demo.smtp_host = Some("bad host!".to_owned());
        assert!(validate(&demo, &framework(&demo), Path::new("/app/public")).is_ok());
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
