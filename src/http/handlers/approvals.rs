// approvals.rs: The Approver's approval queue.
//
// Description:
// Lists submitted requests that the Approver may approve or reject, ordered
// from the earliest submission, with an optional literal title filter.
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

use super::requests::{list_url, signed_in};
use super::{actor, require_role};
use crate::http::input::Query;
use crate::http::wire::{PageInfo, RequestFilters, RequestSummary};
use crate::models::{Role, Status};
use crate::services::requests::{self as service, Listing};

/// `GET /approvals`
pub async fn index(request: Request) -> laravel::Result<Response> {
    let user = signed_in!(request);
    require_role(&user, Role::Approver)?;
    let query = Query::read(&request);
    let q = query
        .q()
        .map_err(|_| laravel::abort(StatusCode::BAD_REQUEST))?;
    let page = query
        .page()
        .map_err(|_| laravel::abort(StatusCode::BAD_REQUEST))?;

    let page = match service::approval_queue(actor(&user), &q, page).await? {
        Listing::Page(page) => page,
        Listing::BeyondLastPage(last) => {
            return Ok(Redirect::to(list_url("/approvals", &q, None, last))
                .status(StatusCode::FOUND)
                .into_response());
        }
    };

    let requests: Vec<RequestSummary> = page.items.iter().map(RequestSummary::from).collect();
    Ok(inertia::render(
        "Approvals/Index",
        props! {
            requests,
            pagination => PageInfo::of(&page),
            filters => RequestFilters { q, status: Some(Status::Submitted) },
        },
    )
    .into_response())
}
