// ingress.rs: Ingress trust registration.
//
// Description:
// Registers the validated REFERENCE_TRUSTED_PROXIES addresses with the
// framework's native trusted proxy mechanism before any request middleware
// runs. Demo mode registers an explicit empty list. A configuration or
// registration failure is recorded and fails the startup readiness check of
// every process, so no process falls back to the framework default.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use std::sync::Mutex;

use laravel::config::Config;
use laravel::http::MiddlewareConfig;

static REGISTRATION_ERROR: Mutex<Option<String>> = Mutex::new(None);

/// Register the trusted ingress peers. The list is empty unless the
/// deployment configuration validates.
pub fn trust_ingress(stack: &mut MiddlewareConfig, config: &Config) {
    let validated = crate::config::validate_config(config);
    let (addresses, problem) = match validated {
        Ok(settings) => (
            settings
                .trusted_proxies
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            None,
        ),
        Err(error) => (Vec::new(), Some(error.to_string())),
    };

    let problem = match stack.try_trust_proxies(&addresses) {
        Ok(_) => problem,
        Err(_) => {
            let _ = stack.try_trust_proxies(std::iter::empty::<&str>());
            Some("the trusted ingress addresses could not be registered".to_owned())
        }
    };

    *REGISTRATION_ERROR
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = problem;
}

/// The recorded configuration or registration failure, if any.
#[must_use]
pub fn ingress_trust_error() -> Option<String> {
    REGISTRATION_ERROR
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}
