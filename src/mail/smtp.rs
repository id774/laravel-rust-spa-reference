// smtp.rs: Deployment SMTP transport through Lettre.
//
// Description:
// Delivers one notification to the single recipient recorded in its
// intent over SMTP with Rustls certificate verification, using either
// STARTTLS, which must succeed before credentials or content are sent, or
// implicit TLS. The entire operation has a timeout of 30 seconds. SMTP 4xx
// replies, timeouts, and connection failures indicate recoverable failures.
// SMTP 5xx replies, invalid recipients, and invalid transport configuration
// indicate permanent failures.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use std::time::Duration;

use laravel::mail::{Email, SentMessage, Transport};
use lettre::message::header::ContentType;
use lettre::message::{Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

use super::{DeliveryFailure, intent_of, message_id};
use crate::config::{SmtpSettings, SmtpTls};
use crate::services::notifications::FailureCategory;

/// The upper bound of one transport operation.
pub const TRANSPORT_BOUND: Duration = Duration::from_secs(30);

/// The deployment SMTP transport.
#[derive(Clone)]
pub struct SmtpTransport {
    transport: AsyncSmtpTransport<Tokio1Executor>,
}

impl std::fmt::Debug for SmtpTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SmtpTransport").finish_non_exhaustive()
    }
}

impl SmtpTransport {
    /// Build a transport from validated SMTP settings without connecting.
    ///
    /// # Errors
    ///
    /// Fails with a permanent delivery failure when the TLS parameters can't
    /// be built, because a repeated attempt can't overcome it.
    pub fn new(settings: &SmtpSettings) -> laravel::Result<Self> {
        let builder = match settings.tls {
            SmtpTls::StartTls => {
                AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&settings.host)
            }
            SmtpTls::Implicit => AsyncSmtpTransport::<Tokio1Executor>::relay(&settings.host),
        }
        .map_err(builder_failure)?
        .port(settings.port)
        .timeout(Some(TRANSPORT_BOUND));
        let builder = match &settings.credentials {
            Some((username, password)) => {
                builder.credentials(Credentials::new(username.clone(), password.clone()))
            }
            None => builder,
        };
        Ok(Self {
            transport: builder.build(),
        })
    }

    /// The transport of the validated deployment configuration.
    ///
    /// # Errors
    ///
    /// Fails when the configuration is invalid or has no SMTP settings.
    pub fn from_settings() -> laravel::Result<Self> {
        let settings = crate::config::settings()?;
        let smtp = settings.smtp.ok_or_else(|| {
            laravel::Error::msg("the SMTP transport is only available in deployment mode")
        })?;
        Self::new(&smtp)
    }

    fn message(email: &Email, intent_id: i64) -> Result<lettre::Message, DeliveryFailure> {
        let invalid = || DeliveryFailure::permanent(FailureCategory::SmtpPermanent);
        let [recipient] = email.to() else {
            return Err(invalid());
        };
        if !email.cc().is_empty() || !email.bcc().is_empty() {
            return Err(invalid());
        }
        let from = Mailbox::new(
            email.from().name().map(str::to_owned),
            email.from().email().parse().map_err(|_| invalid())?,
        );
        let to = Mailbox::new(None, recipient.email().parse().map_err(|_| invalid())?);

        let text = email.text().unwrap_or_default().to_owned();
        let body = match email.html() {
            Some(html) => MultiPart::alternative()
                .singlepart(
                    SinglePart::builder()
                        .header(ContentType::TEXT_PLAIN)
                        .body(text),
                )
                .singlepart(
                    SinglePart::builder()
                        .header(ContentType::TEXT_HTML)
                        .body(html.to_owned()),
                ),
            None => MultiPart::mixed().singlepart(
                SinglePart::builder()
                    .header(ContentType::TEXT_PLAIN)
                    .body(text),
            ),
        };

        lettre::Message::builder()
            .from(from)
            .to(to)
            .subject(email.subject())
            .message_id(Some(message_id(email, intent_id)))
            .multipart(body)
            .map_err(|_| invalid())
    }
}

/// The permanent delivery failure of a TLS transport that can't be built.
fn builder_failure<E>(_error: E) -> laravel::Error {
    DeliveryFailure::permanent(FailureCategory::SmtpPermanent).into()
}

/// Classify an SMTP error into a safe delivery failure.
#[must_use]
pub fn classify(error: &lettre::transport::smtp::Error) -> DeliveryFailure {
    if error.is_permanent() {
        DeliveryFailure::permanent(FailureCategory::SmtpPermanent)
    } else if error.is_transient() {
        DeliveryFailure::recoverable(FailureCategory::SmtpTemporary)
    } else {
        DeliveryFailure::recoverable(FailureCategory::TransportUnavailable)
    }
}

impl Transport for SmtpTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let intent_id = intent_of(email)?;
        let message = Self::message(email, intent_id)?;
        let id = message_id(email, intent_id);

        match tokio::time::timeout(TRANSPORT_BOUND, self.transport.send(message)).await {
            Ok(Ok(_)) => Ok(SentMessage::new(id)),
            Ok(Err(error)) => {
                let failure = classify(&error);
                tracing::warn!(
                    intent.id = intent_id,
                    error.category = failure.category.as_str(),
                    "The SMTP server did not accept a notification"
                );
                Err(failure.into())
            }
            Err(_) => {
                Err(DeliveryFailure::recoverable(FailureCategory::TransportUnavailable).into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::notifications::Delivery;

    #[test]
    fn transport_builder_failure_is_permanent() {
        // Lettre does not expose a way to construct its builder error, and a
        // real failure depends on the host's certificate store. The test
        // therefore applies the same conversion to another error value.
        let error = builder_failure(std::io::Error::other("TLS parameters"));
        let failure = error.downcast_ref::<DeliveryFailure>().unwrap();
        assert_eq!(
            failure.delivery(),
            Delivery::Permanent(FailureCategory::SmtpPermanent)
        );
    }
}
