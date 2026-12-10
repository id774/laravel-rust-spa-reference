// attachments.rs: Attachment upload, download, and removal routes.
//
// Description:
// Uploads one validated file to the caller's draft, streams an authorized
// attachment as a binary download, and removes an attachment from the
// caller's draft. Validation and preliminary permission and revision checks
// take place before any object is written. The attachment operations repeat the
// final checks within their transactions.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::http::{Download, IntoResponse, Request, Response, StatusCode};
use laravel::routing::Params;

use super::requests::{readable, require_owner, signed_in};
use super::{actor, detail_url, invalid, mutation_outcome, path_id, require_role};
use crate::http::input::{self, Form};
use crate::models::Role;
use crate::services::attachments::{self as service, validate_file};

/// `POST /requests/{requestId}/attachments`
pub async fn store(Params(id): Params<String>, request: Request) -> laravel::Result<Response> {
    let user = signed_in!(request);
    require_role(&user, Role::Requester)?;
    let id = path_id(&id)?;
    let record = readable(&user, id).await?;
    require_owner(&user, &record)?;

    let form = Form::read(&request);
    let mut errors = Vec::new();
    let revision = input::revision(&form, &mut errors);
    let file = match form.attachment_file() {
        Ok((name, bytes)) => match validate_file(&name, bytes) {
            Ok(file) => Some(file),
            Err(message) => {
                errors.push(("file", message.to_owned()));
                None
            }
        },
        Err(message) => {
            errors.push(("file", message.to_owned()));
            None
        }
    };
    let (Some(revision), Some(file)) = (revision, file) else {
        return Ok(invalid(&request, detail_url(id), errors));
    };

    let caller = actor(&user);
    if let Err(error) = service::precheck(caller, id, revision).await {
        return mutation_outcome(&request, id, Err(error), "");
    }
    let result = service::upload(caller, id, revision, file)
        .await
        .map(|_| ());
    mutation_outcome(&request, id, result, "The attachment was added.")
}

/// `GET /requests/{requestId}/attachments/{attachmentId}`
pub async fn download(
    Params((id, attachment_id)): Params<(String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let user = signed_in!(request);
    let id = path_id(&id)?;
    let attachment_id = path_id(&attachment_id)?;

    let opened = match service::open(actor(&user), id, attachment_id).await {
        Ok(opened) => opened,
        Err(error) => {
            return match crate::services::Refused::of(&error) {
                Some(_) => Err(laravel::abort(StatusCode::NOT_FOUND)),
                None => Err(error),
            };
        }
    };

    let length = opened.size.to_string();
    let response = Download::try_stream(opened.name, opened.stream)
        .content_type("application/octet-stream")
        .into_response()
        .with_header("x-content-type-options", "nosniff")
        .with_header("cache-control", "private, no-store")
        .with_header("content-length", length);
    Ok(response)
}

/// `DELETE /requests/{requestId}/attachments/{attachmentId}`
pub async fn destroy(
    Params((id, attachment_id)): Params<(String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let user = signed_in!(request);
    require_role(&user, Role::Requester)?;
    let id = path_id(&id)?;
    let attachment_id = path_id(&attachment_id)?;
    let record = readable(&user, id).await?;
    if !service::exists(id, attachment_id).await? {
        return Err(laravel::abort(StatusCode::NOT_FOUND));
    }
    require_owner(&user, &record)?;

    let form = Form::read(&request);
    let mut errors = Vec::new();
    let Some(revision) = input::revision(&form, &mut errors) else {
        return Ok(invalid(&request, detail_url(id), errors));
    };

    let result = service::remove(actor(&user), id, attachment_id, revision).await;
    mutation_outcome(&request, id, result, "The attachment was removed.")
}
