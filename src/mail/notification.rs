// notification.rs: The notification mailable.
//
// Description:
// Renders one notification intent as an email with a plain-text body and an
// HTML body that carry the same meaning. The HTML view escapes all business
// data. The message carries the request ID, title, recorded state, event
// time, a same-origin detail link, and, for rejection, the recorded reason.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::mail::{Mailable, Message, TransportOption};
use laravel::view::{data, view};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::services::notifications::Kind;

/// The transport option that identifies the intent of a message.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct IntentId(pub i64);

impl TransportOption for IntentId {
    const NAME: &'static str = "reference.intent_id";
}

/// One rendered notification.
#[derive(Clone, Debug)]
pub struct Notification {
    pub intent_id: i64,
    pub kind: Kind,
    pub request_id: String,
    pub title: String,
    pub status: String,
    pub occurred_at: String,
    pub reason: Option<String>,
    pub url: String,
}

impl Notification {
    /// Build a notification from an intent's payload snapshot.
    #[must_use]
    pub fn new(intent_id: i64, kind: Kind, request_id: i64, payload: &Value) -> Self {
        let text = |key: &str| {
            payload
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let base = laravel::config().app.url.trim_end_matches('/').to_owned();
        Self {
            intent_id,
            kind,
            request_id: request_id.to_string(),
            title: text("title"),
            status: text("status"),
            occurred_at: text("occurredAt"),
            reason: payload
                .get("reason")
                .and_then(Value::as_str)
                .map(str::to_owned),
            url: format!("{base}/requests/{request_id}"),
        }
    }

    /// The subject of the notification kind.
    #[must_use]
    pub fn subject(&self) -> String {
        let id = &self.request_id;
        match self.kind {
            Kind::Submitted => format!("Request #{id} submitted"),
            Kind::Approved => format!("Request #{id} approved"),
            Kind::Rejected => format!("Request #{id} rejected"),
            Kind::Reminder => format!("Request #{id} awaiting decision"),
        }
    }

    /// The sentence that states the meaning of the notification.
    #[must_use]
    pub const fn summary(&self) -> &'static str {
        match self.kind {
            Kind::Submitted => "A request is awaiting a decision.",
            Kind::Approved => "The request was approved.",
            Kind::Rejected => "The request was rejected.",
            Kind::Reminder => {
                "The reminder waiting period has elapsed, and the submitted request is still awaiting a decision."
            }
        }
    }

    /// The plain-text body.
    #[must_use]
    pub fn text_body(&self) -> String {
        let mut body = format!(
            "{}\n\nRequest: #{}\nTitle: {}\nState: {}\nTime: {}\n",
            self.summary(),
            self.request_id,
            self.title,
            self.status,
            self.occurred_at
        );
        if let Some(reason) = &self.reason {
            body.push_str(&format!("Reason: {reason}\n"));
        }
        body.push_str(&format!(
            "\nView the request after signing in: {}\n",
            self.url
        ));
        body
    }
}

impl Mailable for Notification {
    fn build(&self) -> laravel::Result<Message> {
        let summary = self.summary();
        Ok(Message::new()
            .subject(self.subject())
            .html(view(
                "mail.notification",
                data! {
                    summary,
                    request_id => &self.request_id,
                    title => &self.title,
                    status => &self.status,
                    occurred_at => &self.occurred_at,
                    reason => &self.reason,
                    url => &self.url,
                },
            ))
            .text(self.text_body())
            .with(IntentId(self.intent_id)))
    }
}
