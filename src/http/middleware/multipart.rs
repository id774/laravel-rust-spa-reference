// multipart.rs: Multipart body reader for the upload route.
//
// Description:
// Reads a multipart body of at most 12 MiB into memory before the CSRF
// check, parses its parts so that the upload handler can reject repeated
// fields, and restores the same body for the framework. A larger body is
// rejected with 413 before any handler runs. Other requests pass unchanged.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use laravel::http::{Middleware, Next, Request, Response, StatusCode};
use laravel::stream::StreamExt;

use crate::http::input::{MultipartBody, parse_multipart};
use crate::services::attachments::MAX_UPLOAD_BODY_BYTES;

/// Buffers and parses multipart request bodies.
#[derive(Clone, Copy, Debug)]
pub struct ReadMultipart;

impl Middleware for ReadMultipart {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let content_type = request
            .header("content-type")
            .unwrap_or_default()
            .to_owned();
        let is_multipart = content_type
            .split(';')
            .next()
            .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("multipart/form-data"));
        if !is_multipart {
            return Ok(next.run(request).await);
        }

        let declared = request
            .header("content-length")
            .and_then(|length| length.trim().parse::<usize>().ok());
        if declared.is_some_and(|length| length > MAX_UPLOAD_BODY_BYTES) {
            return Err(laravel::abort(StatusCode::PAYLOAD_TOO_LARGE));
        }

        let mut raw = request.into_http();
        let mut stream = std::mem::take(raw.body_mut()).into_data_stream();
        let mut body = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|_| laravel::abort(StatusCode::BAD_REQUEST))?;
            if body.len() + chunk.len() > MAX_UPLOAD_BODY_BYTES {
                return Err(laravel::abort(StatusCode::PAYLOAD_TOO_LARGE));
            }
            body.extend_from_slice(&chunk);
        }

        let parts = parse_multipart(&content_type, &body);
        raw.extensions_mut().insert(MultipartBody(parts));
        *raw.body_mut() = body.into();

        Ok(next.run(Request::from_http(raw)).await)
    }
}
