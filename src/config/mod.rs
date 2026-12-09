// mod.rs: Typed application configuration.
//
// Description:
// Declares the application-owned configuration section that reads APP_MODE
// and the REFERENCE_ variables, and the validated settings derived from it
// and from the framework configuration. Business modules receive these typed
// values instead of reading environment variables directly.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

mod reference;

pub use reference::{Mode, Reference, Settings, SmtpSettings, SmtpTls, settings, validate_config};
