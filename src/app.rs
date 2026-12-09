// app.rs: Application bootstrap and framework configuration.
//
// Description:
// Builds the Laravel Rust application: compiled migrations, the session
// guard with the application's user provider, the web routes and the
// readiness route, the middleware stack, the ingress trust boundary, error
// rendering through the Inertia Error page, the private attachment disk, and
// the capture and SMTP mail transports.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::Application;
use laravel::config::filesystems::LocalDisk;
use laravel::config::mail::MailerConfig;
use laravel::foundation::ApplicationBuilder;

use crate::http::{errors, middleware};
use crate::models::Users;
use crate::routes;

laravel::db::migrations!(pub fn migrations = "database/migrations");

/// The disk name of the private attachment storage.
pub const PRIVATE_DISK: &str = "private";

/// Configure the application for every process role and for the tests.
pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_config(|config, env| {
            let root = env
                .get::<String>("REFERENCE_PRIVATE_STORAGE_ROOT")
                .filter(|root| !root.trim().is_empty())
                .unwrap_or_else(|| "storage/app/reference-private".to_owned());
            config
                .filesystems
                .add_disk(PRIVATE_DISK, LocalDisk::new(root));

            config
                .mail
                .add_mailer("capture", MailerConfig::custom("capture"));
            config.mail.add_mailer("smtp", MailerConfig::custom("smtp"));
        })
        .with_services(|app| {
            app.mail().extend("capture", async |_app, _mailer| {
                crate::mail::CaptureTransport::from_settings()
            });
            app.mail().extend("smtp", async |_app, _mailer| {
                crate::mail::SmtpTransport::from_settings()
            });
        })
        .with_auth(|auth, _| {
            auth.session::<Users>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .routes(routes::health::routes);
        })
        .with_middleware(|stack, config| {
            stack.web(middleware::configure_web);
            stack.append(middleware::LogRequestCompletion);
            middleware::trust_ingress(stack, config);
        })
        .with_errors(|errors, _| {
            errors::configure(errors);
        })
}
