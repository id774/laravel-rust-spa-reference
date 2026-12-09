// audit.rs: The Administrator's audit page.
//
// Description:
// Lists stored audit records, newest first, optionally filtered by an
// existing request. A filter that does not identify an existing request is
// invalid.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::http::{IntoResponse, Redirect, Request, Response, StatusCode};
use laravel::inertia::{self, props};

use super::requests::signed_in;
use super::require_role;
use crate::http::input::Query;
use crate::http::wire::{AuditEntry, PageInfo};
use crate::models::Role;
use crate::services::audit;
use crate::services::requests::Listing;

/// `GET /admin/audit`
pub async fn index(request: Request) -> laravel::Result<Response> {
    let user = signed_in!(request);
    require_role(&user, Role::Administrator)?;
    let bad_request = || laravel::abort(StatusCode::BAD_REQUEST);
    let query = Query::read(&request);
    let request_id = query.id("requestId").map_err(|_| bad_request())?;
    let page = query.page().map_err(|_| bad_request())?;
    if let Some(id) = request_id
        && !audit::request_exists(id).await?
    {
        return Err(bad_request());
    }

    let page = match audit::list(request_id, page).await? {
        Listing::Page(page) => page,
        Listing::BeyondLastPage(last) => {
            let mut query = form_urlencoded::Serializer::new(String::new());
            if let Some(id) = request_id {
                query.append_pair("requestId", &id.to_string());
            }
            if last > 1 {
                query.append_pair("page", &last.to_string());
            }
            let query = query.finish();
            let url = if query.is_empty() {
                "/admin/audit".to_owned()
            } else {
                format!("/admin/audit?{query}")
            };
            return Ok(Redirect::to(url).status(StatusCode::FOUND).into_response());
        }
    };

    let entries: Vec<AuditEntry> = page.items.iter().map(AuditEntry::from).collect();
    Ok(inertia::render(
        "Admin/Audit",
        props! {
            entries,
            pagination => PageInfo::of(&page),
            requestId => request_id.map(|id| id.to_string()),
        },
    )
    .into_response())
}
