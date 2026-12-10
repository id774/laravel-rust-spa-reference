// requests.rs: Request list, detail, draft, submission, and decision routes.
//
// Description:
// Lists and shows the caller's readable requests, renders the draft forms,
// and performs creation, editing, submission, approval, and rejection.
// Each handler authenticates, checks whether the caller has the required role,
// parses the path identifier, resolves the readable record and the
// action-specific permission, validates the accepted fields, and then calls the
// transactional operation, which repeats the checks under a row lock.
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
use laravel::routing::Params;

use super::{actor, detail_url, invalid, mutation_outcome, path_id, require_role, see_other};
use crate::http::input::{self, Form, Query};
use crate::http::wire::{
    Actions, FeedbackKind, PageInfo, RequestDetail, RequestFilters, RequestSummary,
};
use crate::models::{Role, Status, User};
use crate::services::requests::{self as service, Filters, Listing, RequestRecord};
use crate::services::{Refused, attachments};

/// The maximum permitted title length.
pub const TITLE_MAX: usize = 120;
/// The maximum permitted description length.
pub const DESCRIPTION_MAX: usize = 4000;
/// The maximum permitted length of a rejection reason.
pub const REASON_MAX: usize = 1000;

macro_rules! signed_in {
    ($request:expr) => {
        match $crate::http::handlers::signed_in(&$request).await? {
            Ok(user) => user,
            Err(response) => return Ok(response),
        }
    };
}
pub(crate) use signed_in;

/// The list URL with filters and a page.
#[must_use]
pub fn list_url(path: &str, q: &str, status: Option<Status>, page: i64) -> String {
    let mut query = form_urlencoded::Serializer::new(String::new());
    if !q.is_empty() {
        query.append_pair("q", q);
    }
    if let Some(status) = status {
        query.append_pair("status", status.as_str());
    }
    if page > 1 {
        query.append_pair("page", &page.to_string());
    }
    let query = query.finish();
    if query.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{query}")
    }
}

fn bad_request() -> laravel::Error {
    laravel::abort(StatusCode::BAD_REQUEST)
}

/// `GET /requests`
pub async fn index(request: Request) -> laravel::Result<Response> {
    let user = signed_in!(request);
    let query = Query::read(&request);
    let q = query.q().map_err(|_| bad_request())?;
    let status = query.status().map_err(|_| bad_request())?;
    let page = query.page().map_err(|_| bad_request())?;

    let filters = Filters {
        q: q.clone(),
        status,
    };
    let page = match service::list(actor(&user), &filters, page).await? {
        Listing::Page(page) => page,
        Listing::BeyondLastPage(last) => {
            return Ok(Redirect::to(list_url("/requests", &q, status, last))
                .status(StatusCode::FOUND)
                .into_response());
        }
    };

    let requests: Vec<RequestSummary> = page.items.iter().map(RequestSummary::from).collect();
    Ok(inertia::render(
        "Requests/Index",
        props! {
            requests,
            pagination => PageInfo::of(&page),
            filters => RequestFilters { q, status },
            canCreate => user.role == Role::Requester,
        },
    )
    .into_response())
}

/// `GET /requests/create`
pub async fn create(request: Request) -> laravel::Result<Response> {
    let user = signed_in!(request);
    require_role(&user, Role::Requester)?;
    Ok(inertia::render("Requests/Create", ()).into_response())
}

/// `POST /requests`
pub async fn store(request: Request) -> laravel::Result<Response> {
    let user = signed_in!(request);
    require_role(&user, Role::Requester)?;

    let form = Form::read(&request);
    let mut errors = Vec::new();
    let title = input::bounded_text(&form, "title", TITLE_MAX, &mut errors);
    let description = input::bounded_text(&form, "description", DESCRIPTION_MAX, &mut errors);
    let (Some(title), Some(description)) = (title, description) else {
        return Ok(invalid(&request, "/requests/create".to_owned(), errors));
    };

    match service::create(actor(&user), &title, &description).await {
        Ok(id) => {
            super::flash(
                &request,
                FeedbackKind::Success,
                "The draft was created.",
                None,
            );
            Ok(see_other(detail_url(id)))
        }
        Err(error) if Refused::of(&error) == Some(Refused::Forbidden) => {
            Err(laravel::abort(StatusCode::FORBIDDEN))
        }
        Err(error) => Err(error),
    }
}

/// Resolve a readable request, or fail with 404.
pub(crate) async fn readable(user: &User, id: i64) -> laravel::Result<RequestRecord> {
    service::find_readable(actor(user), id)
        .await?
        .ok_or_else(|| laravel::abort(StatusCode::NOT_FOUND))
}

/// Require that the caller owns the request, or fail with 403.
pub(crate) fn require_owner(user: &User, record: &RequestRecord) -> laravel::Result<()> {
    if record.owner_id == user.id {
        Ok(())
    } else {
        Err(laravel::abort(StatusCode::FORBIDDEN))
    }
}

/// `GET /requests/{requestId}`
pub async fn show(Params(id): Params<String>, request: Request) -> laravel::Result<Response> {
    let user = signed_in!(request);
    let id = path_id(&id)?;
    let (record, attachments) = laravel::db::transaction(async |tx| {
        tx.query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .statement()
            .await?;
        let record = readable(&user, id).await?;
        let attachments = attachments::list(id).await?;
        Ok((record, attachments))
    })
    .await?;

    Ok(inertia::render(
        "Requests/Show",
        props! {
            request => RequestDetail::new(&record, &attachments),
            actions => Actions::for_caller(actor(&user), &record),
        },
    )
    .into_response())
}

/// `GET /requests/{requestId}/edit`
pub async fn edit(Params(id): Params<String>, request: Request) -> laravel::Result<Response> {
    let user = signed_in!(request);
    require_role(&user, Role::Requester)?;
    let id = path_id(&id)?;
    let (record, attachments) = laravel::db::transaction(async |tx| {
        tx.query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .statement()
            .await?;
        let record = readable(&user, id).await?;
        require_owner(&user, &record)?;
        if record.status != Status::Draft {
            return Ok((record, None));
        }
        let attachments = attachments::list(id).await?;
        Ok((record, Some(attachments)))
    })
    .await?;
    let Some(attachments) = attachments else {
        super::flash(
            &request,
            FeedbackKind::Conflict,
            "The request is no longer a draft, so it can't be edited.",
            Some(detail_url(id)),
        );
        return Ok(Redirect::to(detail_url(id))
            .status(StatusCode::FOUND)
            .into_response());
    };

    Ok(inertia::render(
        "Requests/Edit",
        props! { request => RequestDetail::new(&record, &attachments) },
    )
    .into_response())
}

/// `PATCH /requests/{requestId}`
pub async fn update(Params(id): Params<String>, request: Request) -> laravel::Result<Response> {
    let user = signed_in!(request);
    require_role(&user, Role::Requester)?;
    let id = path_id(&id)?;
    let record = readable(&user, id).await?;
    require_owner(&user, &record)?;

    let form = Form::read(&request);
    let mut errors = Vec::new();
    let title = input::bounded_text(&form, "title", TITLE_MAX, &mut errors);
    let description = input::bounded_text(&form, "description", DESCRIPTION_MAX, &mut errors);
    let revision = input::revision(&form, &mut errors);
    let (Some(title), Some(description), Some(revision)) = (title, description, revision) else {
        return Ok(invalid(&request, format!("/requests/{id}/edit"), errors));
    };

    let result = service::update(actor(&user), id, revision, &title, &description).await;
    mutation_outcome(&request, id, result, "The draft was saved.")
}

/// `POST /requests/{requestId}/submit`
pub async fn submit(Params(id): Params<String>, request: Request) -> laravel::Result<Response> {
    let user = signed_in!(request);
    require_role(&user, Role::Requester)?;
    let id = path_id(&id)?;
    let record = readable(&user, id).await?;
    require_owner(&user, &record)?;

    let form = Form::read(&request);
    let mut errors = Vec::new();
    let Some(revision) = input::revision(&form, &mut errors) else {
        return Ok(invalid(&request, detail_url(id), errors));
    };

    let result = service::submit(actor(&user), id, revision).await;
    mutation_outcome(
        &request,
        id,
        result,
        "The request was submitted for approval.",
    )
}

/// `POST /requests/{requestId}/approve`
pub async fn approve(Params(id): Params<String>, request: Request) -> laravel::Result<Response> {
    let user = signed_in!(request);
    require_role(&user, Role::Approver)?;
    let id = path_id(&id)?;
    let record = readable(&user, id).await?;
    require_decider(&user, &record)?;

    let form = Form::read(&request);
    let mut errors = Vec::new();
    let Some(revision) = input::revision(&form, &mut errors) else {
        return Ok(invalid(&request, detail_url(id), errors));
    };

    let result = service::approve(actor(&user), id, revision).await;
    mutation_outcome(&request, id, result, "The request was approved.")
}

/// `POST /requests/{requestId}/reject`
pub async fn reject(Params(id): Params<String>, request: Request) -> laravel::Result<Response> {
    let user = signed_in!(request);
    require_role(&user, Role::Approver)?;
    let id = path_id(&id)?;
    let record = readable(&user, id).await?;
    require_decider(&user, &record)?;

    let form = Form::read(&request);
    let mut errors = Vec::new();
    let revision = input::revision(&form, &mut errors);
    let reason = input::bounded_text(&form, "reason", REASON_MAX, &mut errors);
    let (Some(revision), Some(reason)) = (revision, reason) else {
        return Ok(invalid(&request, detail_url(id), errors));
    };

    let result = service::reject(actor(&user), id, revision, &reason).await;
    mutation_outcome(&request, id, result, "The request was rejected.")
}

fn require_decider(user: &User, record: &RequestRecord) -> laravel::Result<()> {
    if record.owner_id == user.id {
        Err(laravel::abort(StatusCode::FORBIDDEN))
    } else {
        Ok(())
    }
}
