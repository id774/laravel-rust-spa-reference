// input.rs: Strict form and query input parsing and validation.
//
// Description:
// Reads the explicitly accepted fields of a form from the raw request body,
// whether the browser sent JSON, a URL-encoded form, or a multipart upload,
// and reads list filters from the raw query string. Repeated scalar fields
// and non-text values are invalid, and unknown fields are ignored. Each
// validator trims and checks one field as the input contract defines it.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use laravel::http::Request;
use serde::Deserialize;
use serde::de::{self, MapAccess, Visitor};
use serde_json::Value;

use crate::models::Status;

/// The value of one accepted field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Field {
    Missing,
    Repeated,
    NotText,
    Text(String),
}

/// One multipart part.
#[derive(Clone)]
pub struct Part {
    pub name: String,
    pub filename: Option<String>,
    pub bytes: Vec<u8>,
}

impl fmt::Debug for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Part")
            .field("name", &self.name)
            .field("file", &self.filename.is_some())
            .field("size", &self.bytes.len())
            .finish()
    }
}

/// A multipart body that isn't a well-formed form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MalformedMultipart;

impl std::fmt::Display for MalformedMultipart {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("malformed multipart form")
    }
}

impl std::error::Error for MalformedMultipart {}

/// The parts of a multipart body, which the upload middleware parsed.
#[derive(Clone, Debug)]
pub struct MultipartBody(pub Result<Vec<Part>, MalformedMultipart>);

/// The submitted fields of a form.
#[derive(Clone, Debug, Default)]
pub struct Form {
    fields: BTreeMap<String, Vec<Option<String>>>,
    parts: Vec<Part>,
    malformed: bool,
}

impl Form {
    /// Read the form from a request whose body the framework has loaded.
    #[must_use]
    pub fn read(request: &Request) -> Self {
        let content_type = request
            .header("content-type")
            .unwrap_or_default()
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();

        if let Some(MultipartBody(parts)) = request.extension::<MultipartBody>() {
            return match parts {
                Ok(parts) => Self::from_parts(parts.clone()),
                Err(MalformedMultipart) => Self::malformed(),
            };
        }

        let body = request
            .content()
            .map(|bytes| bytes.to_vec())
            .unwrap_or_default();
        if body.is_empty() {
            return Self::default();
        }
        match content_type.as_str() {
            "application/json" => Self::from_json(&body),
            "application/x-www-form-urlencoded" => Self::from_urlencoded(&body),
            _ => Self::malformed(),
        }
    }

    fn malformed() -> Self {
        Self {
            malformed: true,
            ..Self::default()
        }
    }

    /// Parse a URL-encoded body.
    #[must_use]
    pub fn from_urlencoded(body: &[u8]) -> Self {
        let mut form = Self::default();
        for (name, value) in form_urlencoded::parse(body) {
            form.fields
                .entry(name.into_owned())
                .or_default()
                .push(Some(value.into_owned()));
        }
        form
    }

    /// Parse a JSON object body. Only strings count as text values.
    #[must_use]
    pub fn from_json(body: &[u8]) -> Self {
        match serde_json::from_slice::<Entries>(body) {
            Ok(Entries(entries)) => {
                let mut form = Self::default();
                for (name, value) in entries {
                    let text = match value {
                        Value::String(text) => Some(text),
                        _ => None,
                    };
                    form.fields.entry(name).or_default().push(text);
                }
                form
            }
            Err(_) => Self::malformed(),
        }
    }

    fn from_parts(parts: Vec<Part>) -> Self {
        let mut form = Self::default();
        for part in &parts {
            let text = if part.filename.is_some() {
                None
            } else {
                String::from_utf8(part.bytes.clone()).ok()
            };
            form.fields.entry(part.name.clone()).or_default().push(text);
        }
        form.parts = parts;
        form
    }

    /// Whether the body couldn't be read as a form.
    #[must_use]
    pub const fn is_malformed(&self) -> bool {
        self.malformed
    }

    /// The value of a scalar text field.
    #[must_use]
    pub fn field(&self, name: &str) -> Field {
        match self.fields.get(name).map(Vec::as_slice) {
            None | Some([]) => Field::Missing,
            Some([Some(text)]) => Field::Text(text.clone()),
            Some([None]) => Field::NotText,
            Some(_) => Field::Repeated,
        }
    }

    /// The single file uploaded through a field, including the file name
    /// supplied by the client and the file contents.
    ///
    /// # Errors
    ///
    /// Returns a safe message when the field is missing, repeated, or not a file.
    pub fn file(&self, name: &str) -> Result<(String, Vec<u8>), &'static str> {
        let mut matching = self.parts.iter().filter(|part| part.name == name);
        let (Some(part), None) = (matching.next(), matching.next()) else {
            return Err(
                if self.fields.get(name).is_some_and(|values| values.len() > 1) {
                    "Select exactly one file."
                } else {
                    "Select a file to upload."
                },
            );
        };
        match &part.filename {
            Some(filename) => Ok((filename.clone(), part.bytes.clone())),
            None => Err("Select a file to upload."),
        }
    }

    /// Read a file and its optional original browser filename.
    /// # Errors
    /// Returns a field error when the original name is invalid or inconsistent.
    pub(crate) fn attachment_file(&self) -> Result<(String, Vec<u8>), &'static str> {
        let (name, bytes) = self.file("file")?;
        match self.field("originalName") {
            Field::Missing => Ok((name, bytes)),
            Field::Text(original) => {
                crate::services::attachments::validate_name(&original)?;
                if original.replace('"', "%22") != name {
                    return Err("The original file name does not match the uploaded file.");
                }
                Ok((original, bytes))
            }
            Field::Repeated | Field::NotText => {
                Err("The original file name must be supplied once as text.")
            }
        }
    }
}

/// The entries of a JSON object, in order and with repeated keys kept.
struct Entries(Vec<(String, Value)>);

impl<'de> Deserialize<'de> for Entries {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct EntriesVisitor;

        impl<'de> Visitor<'de> for EntriesVisitor {
            type Value = Entries;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Entries, A::Error> {
                let mut entries = Vec::new();
                while let Some((key, value)) = map.next_entry::<String, Value>()? {
                    entries.push((key, value));
                }
                Ok(Entries(entries))
            }
        }

        deserializer.deserialize_map(EntriesVisitor)
    }
}

/// Parse a multipart body with the boundary of its content type.
///
/// # Errors
///
/// Fails when the body isn't a well-formed multipart form.
pub fn parse_multipart(content_type: &str, body: &[u8]) -> Result<Vec<Part>, MalformedMultipart> {
    let boundary = multipart_boundary(content_type)?;

    let delimiter = format!("--{boundary}").into_bytes();
    let separator = format!("\r\n--{boundary}").into_bytes();

    let mut rest = body
        .strip_prefix(delimiter.as_slice())
        .ok_or(MalformedMultipart)?;
    let mut parts = Vec::new();
    loop {
        if let Some(tail) = rest.strip_prefix(b"--") {
            let padding = tail
                .iter()
                .take_while(|&&byte| byte == b' ' || byte == b'\t')
                .count();
            let tail = &tail[padding..];
            return if tail.is_empty() || tail.starts_with(b"\r\n") {
                Ok(parts)
            } else {
                Err(MalformedMultipart)
            };
        }
        rest = rest.strip_prefix(b"\r\n").ok_or(MalformedMultipart)?;
        let end = find(rest, &separator).ok_or(MalformedMultipart)?;
        let (part, after) = rest.split_at(end);
        parts.push(parse_part(part)?);
        rest = &after[separator.len()..];
    }
}

fn multipart_boundary(content_type: &str) -> Result<String, MalformedMultipart> {
    if !valid_header_value(content_type) {
        return Err(MalformedMultipart);
    }
    let mut segments = split_parameters(content_type)?.into_iter();
    if !segments
        .next()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("multipart/form-data"))
    {
        return Err(MalformedMultipart);
    }

    let mut keys = BTreeSet::new();
    let mut boundary = None;
    for segment in segments {
        let (key, value) = segment.split_once('=').ok_or(MalformedMultipart)?;
        let key = key.trim_matches([' ', '\t']);
        if !is_token(key) {
            return Err(MalformedMultipart);
        }
        let key = key.to_ascii_lowercase();
        let is_boundary = key == "boundary";
        if !keys.insert(key) {
            return Err(MalformedMultipart);
        }
        let value = unquote(value.trim_matches([' ', '\t']))?;
        if is_boundary {
            boundary = Some(value);
        }
    }

    boundary
        .filter(|value| {
            !value.is_empty()
                && value.len() <= 70
                && !value.ends_with(' ')
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"'()+_,-./:=? ".contains(&byte))
        })
        .ok_or(MalformedMultipart)
}

fn valid_header_value(value: &str) -> bool {
    value
        .bytes()
        .all(|byte| !byte.is_ascii_control() || byte == b'\t')
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn parse_part(part: &[u8]) -> Result<Part, MalformedMultipart> {
    let split = find(part, b"\r\n\r\n").ok_or(MalformedMultipart)?;
    let headers = std::str::from_utf8(&part[..split]).map_err(|_| MalformedMultipart)?;
    let bytes = part[split + 4..].to_vec();

    let mut disposition = None;
    for line in headers.split("\r\n") {
        let (name, value) = line.split_once(':').ok_or(MalformedMultipart)?;
        if !is_token(name) || !valid_header_value(value) {
            return Err(MalformedMultipart);
        }
        if name.eq_ignore_ascii_case("content-disposition")
            && disposition
                .replace(value.trim_matches([' ', '\t']))
                .is_some()
        {
            return Err(MalformedMultipart);
        }
    }
    let disposition = disposition.ok_or(MalformedMultipart)?;
    let mut segments = split_parameters(disposition)?.into_iter();
    if !segments
        .next()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("form-data"))
    {
        return Err(MalformedMultipart);
    }

    let mut keys = BTreeSet::new();
    let mut name = None;
    let mut filename = None;
    for segment in segments {
        let (key, value) = segment.split_once('=').ok_or(MalformedMultipart)?;
        let key = key.trim_matches([' ', '\t']);
        if !is_token(key) {
            return Err(MalformedMultipart);
        }
        let key = key.to_ascii_lowercase();
        if !keys.insert(key.clone()) {
            return Err(MalformedMultipart);
        }
        let value = unquote(value.trim_matches([' ', '\t']))?;
        match key.as_str() {
            "name" => name = Some(value),
            "filename" => filename = Some(value),
            _ => {}
        }
    }

    Ok(Part {
        name: name.ok_or(MalformedMultipart)?,
        filename,
        bytes,
    })
}

/// Split header parameters at semicolons outside quoted strings.
fn split_parameters(value: &str) -> Result<Vec<String>, MalformedMultipart> {
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut escaped = false;
    for character in value.chars() {
        if escaped {
            current.push(character);
            escaped = false;
            continue;
        }
        match character {
            '\\' if quoted => {
                current.push(character);
                escaped = true;
            }
            '"' => {
                quoted = !quoted;
                current.push(character);
            }
            ';' if !quoted => segments.push(
                std::mem::take(&mut current)
                    .trim_matches([' ', '\t'])
                    .to_owned(),
            ),
            _ => current.push(character),
        }
    }
    if quoted || escaped {
        return Err(MalformedMultipart);
    }
    segments.push(current.trim_matches([' ', '\t']).to_owned());
    Ok(segments)
}

/// Whether a value is a nonempty ASCII MIME token.
fn is_token(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && !b"()<>@,;:\\\"/[]?=".contains(&byte))
}

fn unquote(value: &str) -> Result<String, MalformedMultipart> {
    let Some(quoted) = value.strip_prefix('"') else {
        return if is_token(value) {
            Ok(value.to_owned())
        } else {
            Err(MalformedMultipart)
        };
    };
    let inner = quoted.strip_suffix('"').ok_or(MalformedMultipart)?;
    let mut text = String::with_capacity(inner.len());
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        let character = match character {
            '\\' => characters.next().ok_or(MalformedMultipart)?,
            '"' => return Err(MalformedMultipart),
            other => other,
        };
        if matches!(character, '\r' | '\n' | '\0') {
            return Err(MalformedMultipart);
        }
        text.push(character);
    }
    Ok(text)
}

/// Validation messages, by field name.
pub type FieldErrors = Vec<(&'static str, String)>;

fn text(form: &Form, name: &'static str, errors: &mut FieldErrors) -> Option<String> {
    match form.field(name) {
        Field::Text(value) => Some(value),
        Field::Missing => {
            errors.push((name, format!("The {name} field is required.")));
            None
        }
        Field::Repeated => {
            errors.push((name, format!("The {name} field must be supplied once.")));
            None
        }
        Field::NotText => {
            errors.push((name, format!("The {name} field must be text.")));
            None
        }
    }
}

/// Validate a trimmed text field of 1 through `max` Unicode scalar values.
pub fn bounded_text(
    form: &Form,
    name: &'static str,
    max: usize,
    errors: &mut FieldErrors,
) -> Option<String> {
    let value = text(form, name, errors)?;
    let value = value.trim().to_owned();
    let length = value.chars().count();
    if length == 0 {
        errors.push((name, format!("The {name} field is required.")));
        None
    } else if length > max {
        errors.push((
            name,
            format!("The {name} field must not be longer than {max} characters."),
        ));
        None
    } else if value.contains('\0') {
        errors.push((
            name,
            format!("The {name} field must not contain a null character."),
        ));
        None
    } else {
        Some(value)
    }
}

/// Validate the revision field.
pub fn revision(form: &Form, errors: &mut FieldErrors) -> Option<i64> {
    let value = text(form, "revision", errors)?;
    match positive_id(value.trim()) {
        Some(revision) => Some(revision),
        None => {
            errors.push((
                "revision",
                "The revision must be a positive integer.".to_owned(),
            ));
            None
        }
    }
}

/// Validate the sign-in email field and normalize it.
pub fn email(form: &Form, errors: &mut FieldErrors) -> Option<String> {
    let value = text(form, "email", errors)?;
    let email = crate::services::accounts::normalize_email(&value);
    if email.is_empty() {
        errors.push(("email", "The email field is required.".to_owned()));
        None
    } else if !crate::services::accounts::valid_email(&email) {
        errors.push((
            "email",
            "The email must be a valid email address.".to_owned(),
        ));
        None
    } else {
        Some(email)
    }
}

/// Validate the sign-in password field without changing it.
pub fn password(form: &Form, errors: &mut FieldErrors) -> Option<String> {
    let value = text(form, "password", errors)?;
    if value.is_empty() {
        errors.push(("password", "The password field is required.".to_owned()));
        None
    } else if value.len() > 72 {
        errors.push((
            "password",
            "The password must not be longer than 72 bytes.".to_owned(),
        ));
        None
    } else {
        Some(value)
    }
}

/// Parse a positive decimal integer in the signed 64-bit range.
#[must_use]
pub fn positive_id(value: &str) -> Option<i64> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse::<i64>().ok().filter(|id| *id > 0)
}

/// The raw query parameters, with repeated names kept.
#[derive(Clone, Debug, Default)]
pub struct Query(BTreeMap<String, Vec<String>>);

/// An invalid list query that results in an HTTP 400 response.
#[derive(Clone, Copy, Debug)]
pub struct InvalidQuery;

impl Query {
    /// Read the query string of a request.
    #[must_use]
    pub fn read(request: &Request) -> Self {
        let mut query = BTreeMap::<String, Vec<String>>::new();
        if let Some(raw) = request.uri().query() {
            for (name, value) in form_urlencoded::parse(raw.as_bytes()) {
                query
                    .entry(name.into_owned())
                    .or_default()
                    .push(value.into_owned());
            }
        }
        Self(query)
    }

    fn single(&self, name: &str) -> Result<Option<&str>, InvalidQuery> {
        match self.0.get(name).map(Vec::as_slice) {
            None | Some([]) => Ok(None),
            Some([value]) => Ok(Some(value.as_str())),
            Some(_) => Err(InvalidQuery),
        }
    }

    /// The title filter, trimmed. An empty value disables the title filter.
    ///
    /// # Errors
    ///
    /// Fails when the filter is repeated, contains a null character, or exceeds
    /// 120 Unicode scalar values after trimming.
    pub fn q(&self) -> Result<String, InvalidQuery> {
        let q = self.single("q")?.unwrap_or_default().trim().to_owned();
        if q.chars().count() > 120 || q.contains('\0') {
            return Err(InvalidQuery);
        }
        Ok(q)
    }

    /// The state filter. A missing or empty value includes all available
    /// states.
    ///
    /// # Errors
    ///
    /// Fails when the filter occurs more than once or does not identify a valid
    /// state.
    pub fn status(&self) -> Result<Option<Status>, InvalidQuery> {
        match self.single("status")? {
            None | Some("") => Ok(None),
            Some(value) => Status::parse(value).map(Some).ok_or(InvalidQuery),
        }
    }

    /// The page number, 1 by default.
    ///
    /// # Errors
    ///
    /// Fails when the page is repeated or not a positive integer.
    pub fn page(&self) -> Result<i64, InvalidQuery> {
        match self.single("page")? {
            None => Ok(1),
            Some(value) => positive_id(value).ok_or(InvalidQuery),
        }
    }

    /// An optional positive ID parameter.
    ///
    /// # Errors
    ///
    /// Fails when the parameter is repeated or not a positive integer.
    pub fn id(&self, name: &str) -> Result<Option<i64>, InvalidQuery> {
        match self.single(name)? {
            None => Ok(None),
            Some(value) => positive_id(value).map(Some).ok_or(InvalidQuery),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urlencoded_and_json_forms_reject_repeated_fields() {
        let form = Form::from_urlencoded(b"title=a&title=b&revision=3");
        assert_eq!(form.field("title"), Field::Repeated);
        assert_eq!(form.field("revision"), Field::Text("3".to_owned()));
        assert_eq!(form.field("missing"), Field::Missing);

        let form = Form::from_json(br#"{"title":"a","title":"b","revision":3,"q":null}"#);
        assert_eq!(form.field("title"), Field::Repeated);
        assert_eq!(form.field("revision"), Field::NotText);
        assert!(Form::from_json(b"[1]").is_malformed());
    }

    #[test]
    fn multipart_parsing_keeps_files_and_repeated_names() {
        let body = b"--XyZ\r\nContent-Disposition: form-data; name=\"revision\"\r\n\r\n4\r\n--XyZ\r\n\
Content-Disposition: form-data; name=\"file\"; filename=\"a \\\"b\\\"; c.pdf\"\r\nContent-Type: application/pdf\r\n\r\n%PDF-1\r\n\r\n--XyZ--\r\n";
        let parts = parse_multipart("multipart/form-data; boundary=XyZ", body).unwrap();
        let form = Form::from_parts(parts);
        assert_eq!(form.field("revision"), Field::Text("4".to_owned()));
        let (name, bytes) = form.file("file").unwrap();
        assert_eq!(name, "a \"b\"; c.pdf");
        assert_eq!(bytes, b"%PDF-1\r\n");

        let twice = b"--b\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.pdf\"\r\n\r\n%PDF-\r\n--b\r\n\
Content-Disposition: form-data; name=\"file\"; filename=\"b.pdf\"\r\n\r\n%PDF-\r\n--b--";
        let form =
            Form::from_parts(parse_multipart("multipart/form-data; boundary=b", twice).unwrap());
        assert!(form.file("file").is_err());
        assert!(parse_multipart("multipart/form-data; boundary=b", b"garbage").is_err());
    }

    #[test]
    fn validators_trim_and_bound_values() {
        let mut errors = Vec::new();
        let form = Form::from_urlencoded(b"title=++Hello++&description=+&revision=0");
        assert_eq!(
            bounded_text(&form, "title", 120, &mut errors),
            Some("Hello".to_owned())
        );
        assert_eq!(bounded_text(&form, "description", 4000, &mut errors), None);
        assert_eq!(revision(&form, &mut errors), None);
        assert_eq!(errors.len(), 2);
        assert_eq!(positive_id("9223372036854775807"), Some(i64::MAX));
        assert_eq!(positive_id("9223372036854775808"), None);
        assert_eq!(positive_id("-1"), None);
        assert_eq!(positive_id("+1"), None);
    }

    #[test]
    fn bounded_text_rejects_null_characters() {
        let mut errors = Vec::new();
        let form = Form::from_urlencoded(b"title=A%00B&reason=A%00B");
        assert_eq!(bounded_text(&form, "title", 120, &mut errors), None);
        assert_eq!(bounded_text(&form, "reason", 1000, &mut errors), None);
        let form = Form::from_json(br#"{"description":"A\u0000B","reason":"A\u0000B"}"#);
        assert_eq!(bounded_text(&form, "description", 4000, &mut errors), None);
        assert_eq!(bounded_text(&form, "reason", 1000, &mut errors), None);
        let expected = |name: &'static str| {
            (
                name,
                format!("The {name} field must not contain a null character."),
            )
        };
        assert_eq!(
            errors,
            vec![
                expected("title"),
                expected("reason"),
                expected("description"),
                expected("reason"),
            ]
        );

        let mut errors = Vec::new();
        let form = Form::from_json(br#"{"description":" Line 1\n\tLine 2 "}"#);
        assert_eq!(
            bounded_text(&form, "description", 4000, &mut errors),
            Some("Line 1\n\tLine 2".to_owned())
        );
        assert!(errors.is_empty());
    }

    #[test]
    fn multipart_requires_a_valid_closing_boundary() {
        let body = |closing: &[u8]| {
            let mut body =
                b"--b\r\nContent-Disposition: form-data; name=\"revision\"\r\n\r\n4\r\n--b\r\n\
Content-Disposition: form-data; name=\"file\"; filename=\"a.pdf\"\r\n\r\n%PDF-1\r\n"
                    .to_vec();
            body.extend_from_slice(closing);
            body
        };
        let content_type = "multipart/form-data; boundary=b";
        for closing in [
            b"--b--".as_slice(),
            b"--b--\r\n",
            b"--b-- \t\r\nepilogue",
            b"--b-- \t",
        ] {
            let parts = parse_multipart(content_type, &body(closing)).unwrap();
            assert_eq!(parts.len(), 2);
            let form = Form::from_parts(parts);
            assert_eq!(form.field("revision"), Field::Text("4".to_owned()));
            assert_eq!(
                form.file("file").unwrap(),
                ("a.pdf".to_owned(), b"%PDF-1".to_vec())
            );
        }
        for closing in [b"--b--garbage".as_slice(), b"--b---", b"--b-- \tjunk\r\n"] {
            assert_eq!(
                parse_multipart(content_type, &body(closing)).unwrap_err(),
                MalformedMultipart
            );
        }
    }

    #[test]
    fn multipart_rejects_ambiguous_disposition_parameters() {
        let content_type = "multipart/form-data; boundary=b";
        let body = |headers: &str| {
            let mut body = format!(
                "--b\r\nContent-Disposition: form-data; name=\"revision\"\r\n\r\n4\r\n\
                 --b\r\n{headers}Content-Type: application/pdf\r\n\r\n"
            )
            .into_bytes();
            body.extend_from_slice(b"%PDF-1.7\r\n\0\xff");
            body.extend_from_slice(b"\r\n--b--\r\n");
            body
        };
        let disposition = |value: &str| format!("Content-Disposition: {value}\r\n");

        let valid = r#"form-data; name="file"; filename="report.pdf""#;
        let mut malformed: Vec<String> = [
            r#"form-data; name="file"; name="other"; filename="report.pdf""#,
            r#"form-data; name="file"; NAME="file"; filename="report.pdf""#,
            r#"form-data; name="file"; filename="first.pdf"; FILENAME="second.pdf""#,
            r#"form-data; name="file"; filename="first.pdf"; filename="first.pdf""#,
            r#"form-data; name="file"; filename="report.pdf"#,
            r#"form-data; name="file"; filename="report.pdf"extra"#,
            r#"form-data; name="file"; filename="report.pdf"; bad"#,
            r#"form-data; name="file"; filename=report file.pdf"#,
            r#"form-data; name="file"; filename="report.pdf"; x=1; X=2"#,
            r#"form-data; name="file"; filename="report.pdf\"#,
            r#"form-data; name="file"; filename="report.pdf\\\"#,
            r#"form-data; filename="report.pdf""#,
        ]
        .iter()
        .map(|value| disposition(value))
        .collect();
        malformed.push(disposition(valid) + &disposition(valid));
        malformed.push(
            disposition(valid) + &disposition(r#"form-data; name="file"; filename="other.pdf""#),
        );
        malformed.push(disposition(valid) + &format!("CONTENT-DISPOSITION: {valid}\r\n"));
        malformed.push(String::new());
        for headers in &malformed {
            assert_eq!(
                parse_multipart(content_type, &body(headers)).unwrap_err(),
                MalformedMultipart,
                "{headers:?}"
            );
        }

        for (value, expected) in [
            (
                r#"form-data; name="file"; filename="a \"b\"; c.pdf""#,
                "a \"b\"; c.pdf",
            ),
            (r#"form-data; name="file"; filename="R\\é.pdf""#, "R\\é.pdf"),
            (
                r#"form-data; name="file"; filename="Résumé.pdf""#,
                "Résumé.pdf",
            ),
            ("form-data; name=file; filename=report.pdf", "report.pdf"),
            (
                r#"form-data; name="file"; filename="report.pdf"; creation-date="x""#,
                "report.pdf",
            ),
            (
                r#"FORM-DATA; Name="file"; FileName="report%222026%22.pdf""#,
                "report%222026%22.pdf",
            ),
        ] {
            let parts = parse_multipart(content_type, &body(&disposition(value))).unwrap();
            let form = Form::from_parts(parts);
            assert_eq!(form.field("revision"), Field::Text("4".to_owned()));
            assert_eq!(
                form.file("file").unwrap(),
                (expected.to_owned(), b"%PDF-1.7\r\n\0\xff".to_vec()),
                "{value}"
            );
        }
    }

    /// A form with a revision and a PDF part, delimited by a boundary, with
    /// extra header lines in the file part.
    fn upload_body(boundary: &str, headers: &str) -> Vec<u8> {
        let mut body = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"revision\"\r\n\r\n1\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"file\"; \
             filename=\"report.pdf\"\r\n{headers}\r\n"
        )
        .into_bytes();
        body.extend_from_slice(b"%PDF-1.7\r\n\0\xff");
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        body
    }

    fn assert_upload(parts: Vec<Part>, context: &str) {
        let form = Form::from_parts(parts);
        assert_eq!(
            form.field("revision"),
            Field::Text("1".to_owned()),
            "{context}"
        );
        assert_eq!(
            form.file("file").unwrap(),
            ("report.pdf".to_owned(), b"%PDF-1.7\r\n\0\xff".to_vec()),
            "{context}"
        );
    }

    #[test]
    fn multipart_requires_valid_content_type_and_header_lines() {
        let long = "b".repeat(70);
        for (content_type, boundary) in [
            ("multipart/form-data; boundary=b", "b"),
            ("MULTIPART/FORM-DATA; BOUNDARY=\"b\"", "b"),
            (
                "multipart/form-data; x=\"a;b\"; boundary=b; charset=UTF-8",
                "b",
            ),
            ("multipart/form-data; boundary=\"a b:c?\"", "a b:c?"),
            (&format!("multipart/form-data; boundary={long}"), &long),
            ("multipart/form-data; boundary=\"\\b\"", "b"),
        ] {
            let parts = parse_multipart(content_type, &upload_body(boundary, "")).unwrap();
            assert_upload(parts, content_type);
        }

        let too_long = "b".repeat(71);
        for (content_type, boundary) in [
            ("text/plain; boundary=b", "b"),
            ("multipart/form-data", "b"),
            ("multipart/form-data; boundary=", "b"),
            ("multipart/form-data; boundary=\"\"", "b"),
            ("multipart/form-data; boundary=b; boundary=b", "b"),
            ("multipart/form-data; boundary=b; BOUNDARY=c", "b"),
            ("multipart/form-data; boundary=\"b", "b"),
            ("multipart/form-data; boundary=b\"", "b"),
            ("multipart/form-data; boundary=\"b\"extra", "b"),
            ("multipart/form-data; boundary=b; invalid", "b"),
            ("multipart/form-data; boundary=b; x=1; X=2", "b"),
            ("multipart/form-data; boundary=b; bad name=x", "b"),
            ("multipart/form-data; boundary=b;", "b"),
            (
                &format!("multipart/form-data; boundary={too_long}"),
                &too_long,
            ),
            ("multipart/form-data; boundary=\"é\"", "é"),
            ("multipart/form-data; boundary=\"b \"", "b "),
            ("multipart/form-data; boundary=\"\tb\"", "\tb"),
            ("multipart/form-data; boundary=\"a\tb\"", "a\tb"),
            ("multipart/form-data; boundary=\"a#b\"", "a#b"),
            ("multipart/form-data; boundary=a:b", "a:b"),
            ("multipart/form-data; boundary=b\r", "b"),
            ("multipart/form-data; boundary=b\n", "b"),
            ("multipart/form-data; boundary=b\0", "b"),
            ("multipart/form-data; boundary=b\x7f", "b"),
            ("multipart/form-data; x=\"a\rb\"; boundary=b", "b"),
            ("multipart/form-data;\u{3000}boundary=b", "b"),
            ("multipart/form-data; boundary=b;\u{a0}x=1", "b"),
        ] {
            assert_eq!(
                parse_multipart(content_type, &upload_body(boundary, "")).unwrap_err(),
                MalformedMultipart,
                "{content_type:?}"
            );
        }
        // The colon is accepted only inside a quoted boundary.
        let parts = parse_multipart(
            "multipart/form-data; boundary=\"a:b\"",
            &upload_body("a:b", ""),
        )
        .unwrap();
        assert_upload(parts, "quoted a:b");

        let content_type = "multipart/form-data; boundary=b";
        let headers = "Content-Type: application/pdf\r\nX-Extra: value\r\nX-Empty:\r\n";
        assert_upload(
            parse_multipart(content_type, &upload_body("b", headers)).unwrap(),
            headers,
        );
        let mixed = b"--b\r\nCONTENT-disposition: form-data; name=\"revision\"\r\n\r\n1\r\n\
--b\r\ncontent-DISPOSITION: form-data; name=\"file\"; filename=\"report.pdf\"\r\n\r\n\
%PDF-1.7\r\n\0\xff\r\n--b--\r\n";
        assert_upload(parse_multipart(content_type, mixed).unwrap(), "mixed case");
        for line in [
            "BadHeader\r\n",
            ": value\r\n",
            "Bad Name: value\r\n",
            "X-Test : value\r\n",
            " X-Test: value\r\n",
            "X-Test: value\r\n\tcontinued\r\n",
            "X-Test: value\nmore\r\n",
            "X-Test: value\rmore\r\n",
            "X-Test: a\0b\r\n",
            "X-Test: a\x7fb\r\n",
        ] {
            assert_eq!(
                parse_multipart(content_type, &upload_body("b", line)).unwrap_err(),
                MalformedMultipart,
                "{line:?}"
            );
        }
    }

    #[test]
    fn multipart_accepts_many_distinct_parameters_and_rejects_duplicates() {
        let parameters: String = (0..10_000).map(|index| format!("; x{index}=1")).collect();

        let disposition = format!("form-data; name=\"file\"; filename=\"report.pdf\"{parameters}");
        let body = |disposition: &str| {
            let mut body =
                format!("--b\r\nContent-Disposition: {disposition}\r\n\r\n").into_bytes();
            body.extend_from_slice(b"%PDF-1.7\r\n\0\xff\r\n--b--\r\n");
            body
        };
        let accepted = body(&disposition);
        assert!(accepted.len() < 12 * 1024 * 1024);
        let parts = parse_multipart("multipart/form-data; boundary=b", &accepted).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].name, "file");
        assert_eq!(parts[0].filename.as_deref(), Some("report.pdf"));
        assert_eq!(parts[0].bytes, b"%PDF-1.7\r\n\0\xff");
        assert_eq!(
            parse_multipart(
                "multipart/form-data; boundary=b",
                &body(&format!("{disposition}; X0=2"))
            )
            .unwrap_err(),
            MalformedMultipart
        );

        let content_type = format!("multipart/form-data; boundary=b{parameters}");
        let simple = body("form-data; name=\"file\"; filename=\"report.pdf\"");
        let parts = parse_multipart(&content_type, &simple).unwrap();
        assert_eq!(parts[0].bytes, b"%PDF-1.7\r\n\0\xff");
        assert_eq!(
            parse_multipart(&format!("{content_type}; X0=2"), &simple).unwrap_err(),
            MalformedMultipart
        );
    }

    #[test]
    fn query_filters_preserve_valid_characters_and_reject_invalid_values() {
        let query = |pairs: &[(&str, &str)]| {
            let mut map = BTreeMap::<String, Vec<String>>::new();
            for (name, value) in pairs {
                map.entry((*name).to_owned())
                    .or_default()
                    .push((*value).to_owned());
            }
            Query(map)
        };

        // The title filter keeps every valid inner character and trims only
        // the surrounding whitespace.
        assert_eq!(query(&[]).q().unwrap(), "");
        assert_eq!(query(&[("q", "")]).q().unwrap(), "");
        assert_eq!(query(&[("q", "  Alpha  ")]).q().unwrap(), "Alpha");
        for value in ["A\nB", "A\tB", "A\rB", "A\u{0085}B", "\u{FEFF}A"] {
            assert_eq!(query(&[("q", value)]).q().unwrap(), value, "{value:?}");
        }
        let longest = format!("  {}  ", "\u{20BB7}".repeat(120));
        assert_eq!(
            query(&[("q", &longest)]).q().unwrap(),
            "\u{20BB7}".repeat(120)
        );
        let too_long = "\u{20BB7}".repeat(121);
        for pairs in [
            vec![("q", too_long.as_str())],
            vec![("q", "A\0B")],
            vec![("q", "a"), ("q", "b")],
        ] {
            assert!(query(&pairs).q().is_err(), "{pairs:?}");
        }

        // The audit request filter is either omitted or a positive ID.
        assert_eq!(query(&[]).id("requestId").unwrap(), None);
        assert_eq!(
            query(&[("requestId", "1")]).id("requestId").unwrap(),
            Some(1)
        );
        assert_eq!(
            query(&[("requestId", "9223372036854775807")])
                .id("requestId")
                .unwrap(),
            Some(i64::MAX)
        );
        for pairs in [
            vec![("requestId", "")],
            vec![("requestId", "0")],
            vec![("requestId", "-1")],
            vec![("requestId", "+1")],
            vec![("requestId", "9223372036854775808")],
            vec![("requestId", "x")],
            vec![("requestId", "1"), ("requestId", "2")],
        ] {
            assert!(query(&pairs).id("requestId").is_err(), "{pairs:?}");
        }

        // An empty or omitted state filter still includes every state.
        assert_eq!(query(&[]).status().unwrap(), None);
        assert_eq!(query(&[("status", "")]).status().unwrap(), None);
    }
}
