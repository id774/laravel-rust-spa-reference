# Detailed design: a Laravel Rust SPA reference application

## 1. Purpose and authority

This document defines the implementation-significant behavior of
`laravel-rust-spa-reference` within the scope of
[REQUIREMENTS.md](REQUIREMENTS.md) and the architecture in
[BASIC_DESIGN.md](BASIC_DESIGN.md). It specifies application contracts,
persistence, consistency, recovery, security, background processing,
configuration, and runtime composition. Section 4 is the authoritative
browser-facing contract. Section 6 is the authoritative application data
contract. The implementation policy governs development and maintenance without
changing these contracts.

The application shall implement the current scope only. It shall not introduce a
separate REST API, BFF, client router, distributed workflow service, or
cloud-specific infrastructure. The implementation may choose private helper
names and equivalent framework wiring that preserve all specified behavior.

## 2. Technology baseline and application structure

### 2.1 Supported baseline

| Component | Selection |
| --- | --- |
| Rust | 1.99.0, edition 2024 |
| Laravel Rust | `laravel-rust = "=0.3.0"`, with the `database-postgres` feature and the default Inertia and template features enabled |
| Frontend | React 19.3, Inertia React and Vite integration 3.8, TypeScript 5.9, Tailwind CSS 4.3, Vite Plus 1.8 |
| Frontend tooling | Node.js 24 LTS, at least 24.11.0, with npm |
| Relational database | PostgreSQL 17 |
| SMTP client | `lettre = "=0.11.24"`, asynchronous Tokio SMTP transport with certificate-verifying Rustls support |
| Runtime | Linux containers, Docker Engine and Compose v2 for the documented local and deployment composition |

Laravel Rust is a pre-1.0 framework. Version 0.3.0 is the selected baseline, not
a claim of compatibility with another release. Commit `Cargo.lock` and
`package-lock.json`. Record the exact resolved frontend dependency versions,
Node.js patch version, PostgreSQL image version, and build and runtime image
identifiers in the implementation and its documentation. Dependency resolution
shall not silently change the framework version or selected frontend version
lines. Build images and the Rust toolchain shall be reproducible from the
committed definitions. A later change to a selected version is an explicit
maintenance change.

Use the Laravel Rust 0.3 application conventions, including an application
library named `app`. Use its native web routes and middleware, Inertia
integration, validation, authentication and policies, database transactions and
migrations, private filesystem storage, database queue, console commands,
scheduler, mailables, and testing facilities. The framework documentation is
published at <https://laravel.com/rust/docs>, and the selected crate
documentation is published at <https://docs.rs/laravel-rust/0.3.0/laravel/>. The
implementation shall verify the selected version's actual APIs and runtime
behavior, rather than assume that Laravel PHP APIs are available or that
documentation for a newer version applies.

The required SMTP delivery is implemented through Laravel Rust's custom mail
transport interface using Lettre. Laravel Rust does not provide a built-in SMTP
transport in this baseline. This narrow adapter preserves the native mailable
and mail dispatch mechanism. The demo uses a separate local capture transport
through the same interface. Neither transport owns business operations or retry
scheduling. No Redis, SQS, SES, Resend, S3, Reverb, or external identity
dependency is required.

### 2.2 Source ownership

| Path or module | Responsibility |
| --- | --- |
| `src/app.rs`, `src/main.rs`, `src/lib.rs` | Bootstrap, module registration, process entry point, and framework configuration |
| `src/routes/web.rs` | Browser routes and middleware registration |
| `src/http/handlers/` | HTTP input, authorization, application operations, and response mapping |
| `src/http/middleware/` | Shared Inertia properties and application request context |
| `src/models/`, `src/policies/` | Database models and reusable authorization rules |
| `src/services/` | Transactional request, attachment, audit, notification, and account operations |
| `src/jobs/`, `src/mail/` | Queue jobs, mailables, and mail transport adapters |
| `src/console/`, `src/config/` | Commands, scheduler registration, and typed application configuration |
| `database/migrations/` | Application and framework schema migrations |
| `resources/js/`, `resources/views/`, `resources/css/` | React pages and shared components, Inertia root view, and frontend styles |
| `tests/` and frontend test files | Backend, frontend, contract, and integration verification |
| `scripts/`, `Dockerfile`, `compose.yaml` | Demo commands and container composition |
| `doc/`, `.github/workflows/` | Authoritative specifications, documentation, and continuous integration |

Business operations shall be callable in process by HTTP handlers, commands, or
jobs. Authorization and data invariants belong to the server operations, not to
React components. Ordinary framework defaults may be used only where they
satisfy the specified contracts. Starter examples such as a welcome page,
registration, example API routes, and unrelated scheduled tasks are not part of
the reference.

## 3. Identity, session, and access control

### 3.1 Accounts

Each account has a unique normalized email address, a display name, a
framework-compatible password hash, one role, and a demo marker. The roles are
`REQUESTER`, `APPROVER`, and `ADMINISTRATOR`. Accounts are provisioned
explicitly and are not editable through the browser. Use the framework password
hashing and verification mechanism with its supported bcrypt configuration. Do
not accept a password hash, role, owner identity, or demo marker from a browser
form. Normalize email addresses by trimming surrounding whitespace and
converting ASCII letters to lowercase. The sample accepts ASCII email addresses
of at most 254 characters and display names of 1 to 100 characters after
trimming.

The non-demo database is initialized without sample accounts. The operator
provisions at least one account for each role before starting the web, worker,
and scheduler processes. Demo and non-demo databases shall not be
interchangeable. All accounts in a demo database have the demo marker set, and
no account in a non-demo database has that marker set. Startup and
authentication shall enforce the mode boundary. A deployment shall never use the
fixed demo account identifiers, even if a database was copied from the demo.

### 3.2 Sessions and request protection

Use Laravel Rust's database-backed session and web authentication mechanisms. On
successful sign-in, regenerate the session identifier and invalidate the old
session. On sign-out, invalidate the authenticated session and renew the CSRF
state. Authenticate by the stored account identity on each protected request and
derive the role from the server record. An inactive or missing session cannot
authorize an operation. Sessions expire after 120 minutes of inactivity. Use
encrypted session data, an HttpOnly session cookie with path `/`, no explicit
domain, and SameSite=Lax. Require Secure cookies for non-demo HTTPS access. The
loopback HTTP demonstration is the only supported mode without Secure cookies.
Use the framework's CSRF middleware on every state-changing browser route,
including sign-in and sign-out. The Inertia integration shall use the
framework-supported CSRF mechanism rather than disable verification. An invalid
CSRF request cannot change business or authentication state.

A failed sign-in returns the same generic credential error for an unknown
account and an incorrect password. Do not expose account existence. The sign-in
page never repopulates the password.

Use Laravel Rust's native `laravel::rate_limit` functions `check`, `hit`, and
`clear` with `Limit::per_minute(5)` and the database-backed cache store. For
each structurally valid guest sign-in, check the quota before verifying
credentials. If the quota allows the attempt and credential verification fails,
record the failure with `hit`. After successful credential verification, clear
the key before establishing the authenticated session. If the quota is
exhausted, return HTTP 429 with the framework's `Retry-After` header without
verifying credentials. The framework uses a token bucket with capacity five and
replenishes one attempt per twelve seconds, up to the capacity. Five consecutive
failures before any replenishment exhaust an initially full bucket. The next
attempt before replenishment is denied. A later attempt may be allowed within
the original minute. Denied attempts do not extend the wait. The separate native
check and hit operations do not promise an atomic reservation of a quota slot
for simultaneous password verifications. Do not introduce a separate
fixed-window limiter or claim a strict maximum of five concurrent verifications.
A cache error prevents the sign-in from establishing an authenticated session
and follows the unexpected-failure contract.

Use a dedicated sign-in key derived from the normalized email and the
framework-resolved client IP address. Use the same key for check, hit, and
clear. In demo mode use the connection address resolved without trusting
forwarded headers. In deployment use the framework's client IP resolution with
the ingress trust boundary in section 10.2. The ingress replaces client-supplied
forwarding information, and the application accepts forwarded addresses only
from that trusted ingress. Do not read a caller-supplied forwarding header
directly as the rate-limit address. Normalize the address to its canonical IP
representation, without a port. Do not log credentials or the rate-limit key in
plaintext.

### 3.3 Authorization

Apply the permissions in the basic design. A Requester can read only their own
requests, an Approver can read only submitted or decided requests, and an
Administrator can read all requests. A Requester can mutate only their own
drafts. An Approver can decide only submitted requests owned by another account.
An Administrator cannot perform workflow or attachment mutations. Only an
Administrator can access the administrative audit page.

A route reserved for a different role returns 403 for an authenticated caller. A
request or attachment outside the caller's readable collection returns 404,
without exposing its existence. For a readable record and a caller with the
correct role and ownership, a stale revision or a state that no longer permits
the action is a conflict as defined in section 4.4. The server repeats the
relevant authorization and state checks inside the mutation transaction. The
browser's action flags are presentation hints only.

## 4. Browser-facing contract

### 4.1 Routes and navigation

All application routes use the web middleware group. The page names below
identify React components under `resources/js/pages/`. Route parameters
`requestId` and `attachmentId` identify positive decimal integer IDs in the
signed 64-bit range. A malformed or absent record identifier produces 404,
subject to the evaluation order in section 4.5. Static assets and the health
route in section 11 are not business interfaces.

| Method and path | Access | Input | Successful response |
| --- | --- | --- | --- |
| `GET /` | Anyone | None | 302 to `/requests` if authenticated, otherwise `/login` |
| `GET /login` | Anyone | None | `Auth/Login` for a guest, otherwise 302 to `/requests` |
| `POST /login` | Guest | `email`, `password` | 303 to `/requests` |
| `POST /logout` | Authenticated | None | 303 to `/login` |
| `GET /requests` | Authenticated | List query | `Requests/Index` |
| `GET /requests/create` | Requester | None | `Requests/Create` |
| `POST /requests` | Requester | `title`, `description` | 303 to `/requests/{requestId}` |
| `GET /requests/{requestId}` | Read permission | None | `Requests/Show` |
| `GET /requests/{requestId}/edit` | Owner of draft | None | `Requests/Edit` |
| `PATCH /requests/{requestId}` | Requester, owner | `title`, `description`, `revision` | 303 to `/requests/{requestId}` |
| `POST /requests/{requestId}/submit` | Requester, owner | `revision` | 303 to `/requests/{requestId}` |
| `GET /approvals` | Approver | `q`, `page` | `Approvals/Index` |
| `POST /requests/{requestId}/approve` | Approver | `revision` | 303 to `/requests/{requestId}` |
| `POST /requests/{requestId}/reject` | Approver | `revision`, `reason` | 303 to `/requests/{requestId}` |
| `POST /requests/{requestId}/attachments` | Requester, owner | Multipart `file`, `revision`, `originalName` (optional) | 303 to `/requests/{requestId}` |
| `GET /requests/{requestId}/attachments/{attachmentId}` | Read permission | None | 200 binary download |
| `DELETE /requests/{requestId}/attachments/{attachmentId}` | Requester, owner | `revision` | 303 to `/requests/{requestId}` |
| `GET /admin/audit` | Administrator | `requestId` (optional), `page` | `Admin/Audit` |

The approval queue includes only submitted requests the caller is allowed to
decide. The request detail page includes the decision controls and attachments
appropriate to the caller. No separate attachment listing route is required.
Register static routes before overlapping parameterized routes. All unsupported
business paths or methods return the framework's 404 or 405 response. An
authenticated request to the guest-only sign-in action returns 303 to
`/requests` without changing authentication state.

A direct page request receives the HTML root document with the initial Inertia
page. An Inertia visit receives the framework's Inertia response, with the same
component and properties. Navigation uses Inertia links and forms, and does not
require a separate JSON endpoint. Binary downloads use ordinary browser
navigation, not an Inertia page visit. Preserve the framework's Inertia
asset-version negotiation and full-page reload behavior when assets change. Do
not use the Inertia protocol's 409 location or asset-version response to
represent business conflicts.

### 4.2 Input validation

| Input | Validation and normalization |
| --- | --- |
| `email` | Required, normalized as in section 3.1, valid email syntax, at most 254 characters |
| `password` | Required non-empty string, at most 72 UTF-8 bytes, unchanged before verification |
| `title` | Required string, trim surrounding whitespace, 1 to 120 Unicode scalar values |
| `description` | Required string, trim surrounding whitespace, 1 to 4000 Unicode scalar values |
| `revision` | Required positive decimal integer in the signed 64-bit range |
| `reason` | Required for rejection, trim surrounding whitespace, 1 to 1000 Unicode scalar values |
| `q` | Optional string, trim surrounding whitespace, at most 120 Unicode scalar values, no U+0000. An absent or empty value means no title filter |
| `status` | Optional single value `DRAFT`, `SUBMITTED`, `APPROVED`, or `REJECTED`. Absence or an empty value means all states available to the caller |
| `page` | Optional positive integer, default 1 |
| `requestId` audit filter | Optional positive decimal integer in the signed 64-bit range identifying an existing request. An empty value is invalid when supplied |
| `file` | One multipart file satisfying section 8 |
| `originalName` | Optional multipart text field containing the original display filename, validated as in section 8.1 |

Reject invalid values and duplicate values for scalar fields. Validate all
inputs server-side. Use only explicitly accepted fields for business mutations.
Unknown fields shall not change state, grant permissions, or override
server-managed fields. Do not treat a blank value as a valid title, description,
or rejection reason. Use bound database parameters and escape the title filter's
SQL wildcard characters so that it represents a literal case-insensitive
substring. Do not construct SQL from user input.

Reject U+0000 in the title, description, and rejection reason as a field
validation error before writing to PostgreSQL. Reject U+0000 in the title
filter as an invalid query. Other characters allowed in stored titles are
also allowed in the title filter. Browser controls must accept strings
within the server's trimmed Unicode scalar value limits, subject to the
standard normalization of line endings to LF in browser text areas. Use
text areas for the title and title filter so that line feeds are preserved.
Do not truncate input or apply a UTF-16 code unit limit to these fields or
the title filter. The server retains its input validation and trimming rules
for direct HTTP requests.

### 4.3 Page data and presentation

The following wire types describe the application properties rather than the
Inertia protocol envelope. Property names use camelCase. IDs and revisions are
decimal strings to preserve 64-bit integer precision in JavaScript. Times are
UTC RFC 3339 strings. A nullable field is present with `null` when absent. Lists
are arrays. Boolean values are JSON booleans. No model is serialized directly
when it contains internal or sensitive fields.

| Type | Fields |
| --- | --- |
| `Identity` | `id`, `name`, `email`, `role` |
| `Actor` | `id`, `name` |
| `RequestSummary` | `id`, `title`, `status`, `owner` (Actor), `revision`, `createdAt`, `updatedAt`, `submittedAt` (nullable), `decidedAt` (nullable) |
| `Decision` | `actor` (Actor), `decidedAt`, `reason` (nullable for approval) |
| `Attachment` | `id`, `name`, `mediaType`, `size` (bytes as a number), `createdAt`, `downloadUrl` |
| `RequestDetail` | All RequestSummary fields plus `description`, `decision` (Decision or null), `attachments` (Attachment array) |
| `Actions` | `edit`, `submit`, `addAttachment`, `removeAttachment`, `approve`, `reject` (booleans) |
| `PageInfo` | `page`, `perPage`, `total`, `lastPage` (non-negative safe JSON integers, with page and lastPage at least 1) |
| `RequestFilters` | `q` (string), `status` (state or null) |
| `AuditEntry` | `id`, `requestId`, `actor` (Actor), `operation`, `occurredAt`, `revision`, `fromStatus` and `toStatus` (nullable), `changes` (as defined in section 7.4) |
| `Feedback` | `kind` (`success`, `conflict`, or `error`), `message`, `reloadUrl` (same-origin relative URL or null) |

Shared properties are `auth.user` (Identity or null) and `errors` (a
field-name-to-message mapping using the framework's Inertia validation error
format). Operation feedback is provided as one-time Inertia flash data under
`feedback` with the Feedback shape. Feedback is absent when there is no message.
Do not expose session IDs, password hashes, storage keys, outbox payloads,
private filesystem paths, or another user's email address through business page
data.

| Page | Additional properties |
| --- | --- |
| `Auth/Login` | None |
| `Requests/Index` | `requests` (RequestSummary array), `pagination` (PageInfo), `filters` (RequestFilters), `canCreate` (boolean) |
| `Requests/Create` | None |
| `Requests/Edit` | `request` (RequestDetail) |
| `Requests/Show` | `request` (RequestDetail), `actions` (Actions) |
| `Approvals/Index` | `requests` (RequestSummary array), `pagination` (PageInfo), `filters` (RequestFilters with status `SUBMITTED`) |
| `Admin/Audit` | `entries` (AuditEntry array), `pagination` (PageInfo), `requestId` (nullable ID) |
| `Error` | `status` (HTTP status number), `message` (safe string), `correlationId` (string or null) |

Requests are ordered by `updated_at` descending and ID descending. The approval
queue is ordered by `submitted_at` ascending and ID ascending. Audit entries are
ordered by `occurred_at` descending and ID descending. Attachments on a request
detail page are ordered by `created_at` ascending and ID ascending. Use 20
records per page. Compute counts and pages over the authorized filtered
collection. An empty collection returns an empty array, total 0, and lastPage 1.
A requested page beyond lastPage redirects to the last available page with the
same filters. An invalid list query returns 400 with a safe error page rather
than broadening the collection. The Approver's request list can include
submitted and decided states, but never drafts. The approval queue has a fixed
submitted-state filter.

Read the request and its attachments for the detail and edit pages from one
PostgreSQL snapshot. Read the total count and page records for each request,
approval, and audit list from one snapshot. A later HTTP request may observe
changes committed since the preceding snapshot. See section 5.1 for the
read-only transaction boundary.

The UI shall show the current role and provide only the corresponding
navigation. Use reusable layout, form controls, paginated lists, and validation
and feedback components. Preserve search and filter values in the URL. Do not
show successful mutation feedback before the server confirms the result. Disable
duplicate form submission while a request is pending without relying on that
behavior for concurrency protection. Display stale-state conflicts and offer the
latest authorized detail page. Do not silently replay a mutation after a
conflict. Display file names as text, and do not render untrusted descriptions
or reasons as HTML. Display the actual request state and decision information to
authorized users.

### 4.4 Responses and failures

| Condition | Browser-facing result |
| --- | --- |
| Successful page or binary retrieval | 200 with the appropriate representation |
| Successful mutation | 303 to the contracted page, with one-time success feedback when appropriate |
| Missing or expired authentication | 302 for GET or 303 for a mutation to `/login`, with no replay of the mutation |
| Invalid sign-in or form input | Redirect to the relevant form or request detail with field errors. Use a 303 redirect after the submitted operation and the framework's Inertia validation flow |
| Invalid CSRF protection | 403 with a safe error page and no operation. The user can reload the relevant page before trying again |
| Authenticated caller with incorrect role, or readable record with action-specific authorization denied | 403 with a safe error page |
| Malformed record identifier, missing record, or record outside the readable collection | 404 with a safe error page |
| Invalid list or audit filter | 400 with a safe error page |
| Stale revision or disallowed current state | 303 to the current authorized detail page with conflict feedback and no successful mutation feedback. For a direct edit page no longer in a draft state, use 302 to the detail page with conflict feedback |
| Unsupported method | 405 |
| Oversized HTTP upload | 413 with a safe error page if the body exceeds the configured request limit |
| Sign-in rate limit | 429 with a safe error response and the framework `Retry-After` header |
| Storage unavailable or a required attachment object missing | 503 with a safe error page and a correlation identifier |
| Unexpected application, database, or commit failure | 500 with a safe error page and a correlation identifier |

Use a safe Inertia error page for ordinary page or form visits and a safe
non-binary HTTP error response for failed downloads. Do not return an attachment
body on an authorization or storage failure. Validation redirects preserve
eligible form fields but not passwords or file contents. A file must be selected
again after a failed upload. Use server-selected redirect destinations, not
unvalidated Referer headers or caller-supplied external URLs. An unknown commit
outcome is not reported as a confirmed success or confirmed rollback. Display an
error asking the user to reload and inspect the current record before submitting
again. If a committed mutation's response is lost, the persisted revision and
lifecycle prevent a repeated mutation from creating a second successful
transition. No automatic retry of browser mutations is required.

### 4.5 Request evaluation and failure precedence

Unknown paths and unsupported methods return the routing outcomes in section
4.1. Transport and framework middleware rejection, including the configured HTTP
body limit and CSRF protection, may occur before the business handler. No such
rejection may mutate business or authentication state. The precedence below
applies to a matched operation that reaches application evaluation after those
protections.

Evaluate protected application operations in the following order, omitting steps
that do not apply:

1. Authenticate the session. Return the contracted sign-in redirect if
   authentication is missing or expired.
2. Enforce the route's coarse role requirement. Return 403 if it is not
   satisfied, without consulting the addressed business record.
3. Validate addressed path identifiers. Return 404 for a malformed or
   out-of-range identifier.
4. Resolve the record within the caller's readable collection, including the
   parent association for an attachment. Return 404 for a missing or unreadable
   record. Enforce any additional action-specific role or ownership restriction
   and return 403 if it fails.
5. Validate the structure and values of the accepted form or query inputs.
   Invalid form input returns the contracted validation redirect. Invalid list
   or audit query input returns 400. An audit filter naming a nonexistent
   request is invalid.
6. For an existing-request mutation, apply the transactional checks in section
   5.1. Recheck identity, permission, and readable state, then compare the
   revision before checking the required lifecycle state. A stale revision or
   disallowed current state returns conflict feedback. For the direct edit page,
   check its draft state after access has been established.
7. Perform the operation and report its contracted result only after the
   required commit or successful retrieval.

Input validation and early authorization for file operations occur before
writing an object. Section 8 owns the final checks and storage recovery
ordering. The early checks use the same permission and conflict outcomes as the
final checks. A state or revision change during the write is handled by the
final transactional check. The first failing check in the applicable sequence
determines the response. Do not reveal whether a record exists through a role
denial or through a validation response directed at an unreadable record.

The guest sign-in operation first checks whether a session is already
authenticated, validates its credential input, and then applies the rate-limit
and credential behavior in section 3.2. An exhausted quota is distinct from an
invalid credential result. The sign-out operation uses the protected-session and
CSRF requirements in section 3.2.

These outcomes are application contracts, not a requirement to create a second
HTTP framework. Use native routing, middleware, and handlers in the order needed
to preserve them.

## 5. Application operations and consistency

### 5.1 Transaction and revision protocol

PostgreSQL transactions use READ COMMITTED isolation unless a read-only page
snapshot is specified below. All existing-request mutations carry the revision
last observed by the caller. Start a transaction, lock the request row for
update, verify the current authenticated account, role, ownership, and readable
state, compare the expected revision, then verify the required lifecycle state
and apply the change. Recheck permission using current stored state. A
successful mutation increments the revision by exactly one and changes
`updated_at`. Request creation assigns revision 1. Obtain one database-generated
UTC operation time after acquiring the required request lock, and use that time
for all corresponding timestamps within the transaction. A failed check,
affected-row mismatch, or database error must not leave a partial business
change. The normal request mutation never automatically retries a stale
revision. A retry due to a transient database failure must not occur after an
uncertain commit.

The request detail and edit reads and the request, approval, and audit list
reads use separate read-only REPEATABLE READ transactions. Set the isolation
level and read-only mode before the first data query. Use the same transaction
connection for all related reads and finish the transaction before rendering
the response. Preserve the existing authorization checks and their precedence.
These reads do not lock request rows for mutation or change business data.
Mutation transactions and the shared-lock download protocol retain READ
COMMITTED isolation.

The edit form retains the revision associated with its initial title and
description. A validation redirect may refresh the page properties while
preserving the user's input. Do not replace the retained revision with the
new page revision in that case. The next valid submission must conflict if
another operation has advanced the stored revision. Opening a fresh edit
page initializes the form from the newly loaded request.

Use the framework's transaction facility and its transaction-bound query or
model operations. Use parameterized PostgreSQL SQL through the same connection
when native model operations cannot express row locking or a required
constraint. The request revision is an optimistic concurrency token, while row
locking serializes the final checks and related record changes. Audit and outbox
insertion occur inside the same transaction, before commit. Do not independently
commit them through a callback, job, or listener. External mail and file
deletion are not database writes and cannot participate in database atomicity.

### 5.2 Workflow operations

| Operation | Required initial state | Result | Audit operation | Notification kind |
| --- | --- | --- | --- | --- |
| Create | No record | `DRAFT`, revision 1 | `REQUEST_CREATED` | None |
| Edit | `DRAFT` | `DRAFT`, revision +1, replace title and description | `DRAFT_UPDATED` | None |
| Add attachment | `DRAFT` | `DRAFT`, revision +1, add metadata | `ATTACHMENT_ADDED` | None |
| Remove attachment | `DRAFT` | `DRAFT`, revision +1, remove metadata | `ATTACHMENT_REMOVED` | None |
| Submit | `DRAFT` | `SUBMITTED`, revision +1, set submission time | `REQUEST_SUBMITTED` | `SUBMITTED` |
| Approve | `SUBMITTED` | `APPROVED`, revision +1, set decision actor and time | `REQUEST_APPROVED` | `APPROVED` |
| Reject | `SUBMITTED` | `REJECTED`, revision +1, set decision actor, time, and reason | `REQUEST_REJECTED` | `REJECTED` |

On creation, derive the owner from the authenticated Requester and set the
initial timestamps. On edit, validate the new title and description even if
unchanged. Each accepted edit increments the revision and records the operation.
On submission, revalidate the stored required fields. On approval and rejection,
do not change the request title, description, owner, submission time, or
attachments. The rejection reason is mandatory and stored only for rejection. No
transition out of a terminal state is permitted. A state transition never occurs
as a side effect of reading or listing a request.

Select submission recipients from the persisted Approver accounts at the time of
the transaction, excluding the owner. Create a separate durable intent for each
recipient. Decision notifications target the persisted Requester who owns the
request. The provisioning invariant in section 11 ensures at least one Approver
and valid role assignments. Missing required recipient data or an inability to
persist its intent prevents the business transition from committing. The failure
is an application configuration or database error, not a successful submission
without notification intent.

### 5.3 Concurrency outcomes

Concurrent mutations on one request compete for the same row lock and revision.
A submission and an attachment addition or removal cannot both succeed using the
same revision. Two decisions using the same revision cannot both succeed. The
first committed operation advances the revision. The other operation observes
the new state or revision, rolls back any business writes, and returns the
contracted conflict response. Transactions on unrelated requests do not require
an application-wide lock. A failure to write the required audit or outbox
records rolls back the associated business transaction. A committed state change
is not reversed by a subsequent delivery or cleanup failure.

## 6. Application data contract

### 6.1 Common conventions

Use PostgreSQL identity-generated `bigint` primary keys for accounts, requests,
attachments, audit records, and notification intents. Use `timestamptz` for
business timestamps and store them in UTC. Numeric IDs must be positive. Use
foreign keys with restrictive deletion behavior for persistent business history.
No browser operation deletes requests, users, decisions, or audit records. All
fields listed below are required unless marked nullable. Application string
limits in section 4.2 are also enforced by database constraints where
applicable. Use text values with CHECK constraints for the finite status and
role sets. Do not use a separate decision table or a generic workflow schema.

### 6.2 Tables

| Table | Columns and constraints |
| --- | --- |
| `users` | `id` bigint identity PK, `email` varchar(254) unique normalized, `name` varchar(100), `password` text containing only the framework hash, `role` text constrained to the three roles, `is_demo` boolean, `created_at` and `updated_at` timestamptz |
| `requests` | `id` bigint identity PK, `owner_id` bigint FK users, `title` varchar(120), `description` varchar(4000), `status` text, `revision` bigint positive, `created_at` and `updated_at` timestamptz, `submitted_at` nullable timestamptz, `decided_by` nullable bigint FK users, `decided_at` nullable timestamptz, `rejection_reason` nullable varchar(1000) |
| `file_objects` | `storage_key` UUID PK, `state` text (`STAGING`, `LIVE`, `DELETE_PENDING`), `created_at` timestamptz, `cleanup_after` nullable timestamptz |
| `attachments` | `id` bigint identity PK, `request_id` bigint FK requests, `storage_key` UUID unique FK file_objects, `original_name` varchar(255), `media_type` text constrained to the three supported media types, `size_bytes` bigint between 1 and 10485760, `created_at` timestamptz |
| `audit_records` | `id` bigint identity PK, `request_id` bigint FK requests, `actor_id` bigint FK users, `operation` text constrained to the seven operations in section 5.2, `occurred_at` timestamptz, `revision` bigint positive, `from_status` and `to_status` nullable text, `changes` JSONB object. Unique (`request_id`, `revision`) |
| `notification_intents` | `id` bigint identity PK, `request_id` bigint FK requests, `recipient_id` bigint FK users, `recipient_email` varchar(254), `kind` text (`SUBMITTED`, `APPROVED`, `REJECTED`, `REMINDER`), `occurrence_key` text, `payload` JSONB object, `status` text (`PENDING`, `PROCESSING`, `SENT`, `FAILED`, `CANCELLED`), `created_at` and `updated_at` timestamptz, `attempt_count` integer default 0, `next_attempt_at` nullable timestamptz, `dispatch_after` nullable timestamptz, `claim_token` nullable UUID, `claim_expires_at` nullable timestamptz, `sent_at` nullable timestamptz, `last_error_code` nullable text. Unique (`request_id`, `kind`, `occurrence_key`, `recipient_id`) |

Constrain request states as follows. A draft has no submission or decision
information. A submitted request has a submission time and no decision
information. An approved or rejected request has a submission time, a decision
actor different from its owner, and a decision time not earlier than submission.
Approval has no rejection reason. Rejection has a non-blank rejection reason.
Creation and modification times are ordered, and any submission or decision time
is between creation and the most recent modification. Check that titles and
descriptions are not empty after application normalization. Validate the owner
and decision actor roles in the application transaction, since those conditions
involve other rows.

An available attachment has a committed metadata row referencing a `LIVE` file
object. A `STAGING` or `DELETE_PENDING` object is not an available attachment.
Its `cleanup_after` is required. A `LIVE` object has no cleanup deadline. A file
object must not be removed while an attachment refers to it. Application
operations maintain the metadata and object-state invariant in the same
transaction. The FK prevents deleting a registry row referenced by metadata. The
filesystem path is derived only from the UUID, never the user filename.

For an intent, `attempt_count` is non-negative and is the number of claims in
the current bounded delivery cycle. A `PENDING` intent has `next_attempt_at` and
`dispatch_after`, no active claim, and no sent timestamp. A `PROCESSING` intent
has a claim token and expiry, no next attempt time or dispatch reservation, and
no sent timestamp. Terminal intents have no active claim, next attempt time, or
dispatch reservation. Only `SENT` has `sent_at`. A `FAILED` intent has a safe
error code. Status changes after creation are made only by the delivery,
decision cancellation, and recovery operations in section 9. The unique
occurrence key is the string `revision:<decimal revision>` for submission and
decision, and `first-reminder` for the one reminder per request and recipient.
Never reuse the key to represent a different business occurrence.

### 6.3 Indexes and migrations

Provide indexes supporting `requests(owner_id, updated_at, id)`,
`requests(status, updated_at, id)`, `requests(status, submitted_at, id)`,
`attachments(request_id, id)`, `audit_records(request_id, occurred_at, id)`,
`audit_records(occurred_at, id)`, `file_objects(state, cleanup_after)`,
`notification_intents(status, next_attempt_at, dispatch_after, id)`, and
`notification_intents(status, claim_expires_at, id)`. The unique constraints
provide their own indexes. The sample's bounded title search does not require a
separate full-text service. Use framework-provided PostgreSQL migrations for the
database session, queue, failed jobs, and database cache tables required by the
selected configuration. The framework owns their schema. Application migrations
define the tables above and their constraints and indexes, in foreign-key
dependency order. Use forward migrations and the framework migration history.
Running migration on an already current database must not drop, reseed, or
recreate data. A failed migration prevents startup until the problem is
corrected.

## 7. Audit and diagnostics

### 7.1 Audit operations

Record one immutable application audit row for every committed business mutation
in section 5.2, with its actor, request, operation time, and resulting revision.
Creation has `from_status = null` and `to_status = DRAFT`. State transitions
contain both states. Draft edits and attachment changes have both states set to
`DRAFT`. The audit record and the operation share the same database transaction.
Do not record a successful audit event for a rejected mutation. Operational
delivery attempts, scheduler runs, authorization failures, and cleanup work do
not create additional business audit events. They have their own operational
state or logs.

### 7.2 Administrative access

Only Administrators can list audit records. The administrator can filter by
request and paginate. Display the operation, time, actor, resulting revision,
state change, and structured changed-field information. Use the stored audit
data, not a reconstructed comparison of current request records. The sample
provides no normal update or deletion operation for the audit table. Restrict
database permissions according to the documented runtime and migration roles.

### 7.3 Operational logs

Write structured application logs to standard error in containers. Each HTTP
request, queued job, and scheduled command has a correlation identifier. Log
operation name, result, duration, and the necessary internal record or intent
identifiers. Failed operations include a safe error category. Delivery and
cleanup logs identify attempts and terminal failures without including email
bodies, addresses, credentials, attachment bytes, or request descriptions. Do
not use a log entry as proof of a committed business operation. The demo mail
capture is a separate persistent store, not an application log channel. An
unexpected failure can be correlated with the safe error response without
exposing a stack trace to the browser.

Record an application completion event for each HTTP response, queued delivery
job execution, and scheduled task invocation at the normal information log
level. Use the framework request identifier for HTTP and a distinct execution
identifier for each job or task invocation. Include the operation, outcome,
and elapsed time in milliseconds as structured fields. Include the HTTP status
or applicable intent and task identifiers, and a safe category for failures.
A redirect is an HTTP outcome rather than proof of a business mutation. A
scheduled scan with deferred cleanup or dispatch failures reports a partial
failure. Preserve the native framework context and the existing error and
recovery behavior.

### 7.4 Audit change payloads

Use the following JSON object keys in `audit_records.changes`, with camelCase
wire keys and decimal string IDs. Values are captured from the committed
mutation. No unspecified payload field is required. Display business text as
plain text. Do not include credentials, session data, storage paths, or file
bodies.

| Operation | Payload |
| --- | --- |
| `REQUEST_CREATED` | `title`, `description` |
| `DRAFT_UPDATED` | `before` and `after`, each containing `title` and `description` |
| `ATTACHMENT_ADDED`, `ATTACHMENT_REMOVED` | `attachmentId`, `name`, `mediaType`, `size` |
| `REQUEST_SUBMITTED` | Empty object, because the state columns record the change |
| `REQUEST_APPROVED` | Empty object, because the state and actor columns record the decision |
| `REQUEST_REJECTED` | `reason` |

## 8. Private attachment handling

### 8.1 Validation and storage layout

The application accepts one file per upload. The allowed media types and file
extensions are PDF (`application/pdf`, `.pdf`), PNG (`image/png`, `.png`), and
JPEG (`image/jpeg`, `.jpg` or `.jpeg`). Require a file of 1 through 10485760
bytes (10 MiB). Limit the complete multipart body to 12 MiB. Check the actual
byte count and the file signature against the selected extension and recognized
format. Do not trust the multipart Content-Type alone. Accept case-insensitive
extensions, and reject an unrecognized or inconsistent type. These checks are
format identification, not a malware scan or a guarantee that a document is safe
to open.

Reject a malformed multipart closing boundary before beginning storage work.
After the closing delimiter, permit an empty remainder or optional space and
tab padding followed by the end of the body or a CRLF and epilogue. Reject
other characters on the closing delimiter line.

The browser also submits the selected file's original name as the multipart
text field `originalName`. Browser multipart serialization can represent both
an original double quote and a literal `%22` as `%22` in the filename parameter.
When `originalName` is supplied, validate it under the filename rules below.
Require the filename parameter, after quoted-string parsing, to equal that
original name with only double quotes replaced by `%22`. Reject repeated,
non-text, invalid, or inconsistent original names as file field errors. Store
the original name without trimming or percent decoding. Direct HTTP uploads
that omit the field retain the parsed filename parameter as their display name.

Require exactly one valid boundary parameter in the multipart Content-Type.
The boundary contains 1 to 70 ASCII characters from the MIME boundary character
set and must not end with a space. Reject malformed or repeated Content-Type
parameters. Each part header line must have a valid field name and a colon.
Reject folded headers and ASCII control characters in header values other than
a horizontal tab. Require exactly one Content-Disposition header per part.
Reject missing or repeated disposition headers, malformed parameter syntax,
repeated parameter names without regard to ASCII case, and unterminated quoted
strings or quoted pairs. Ignore well-formed unknown parameters and headers.
Preserve valid quoted names and their literal percent signs. Malformed multipart
metadata rejected by the framework returns HTTP 400. Parsing failures detected
by the application follow the existing upload field validation response with
HTTP 303. Neither rejection path starts storage work or changes business data.

The original name is the display filename and is at most 255 Unicode scalar
values. Reject an empty name, `.` or `..`, NUL, control characters, and path
separators `/` and `\`. Store a UUID generated with a cryptographically secure
random generator as the storage key. Use the configured private disk with a path
`attachments/<UUID>`, where the UUID is canonical lowercase text. No user input
is interpolated into that path. Never overwrite an existing object with a new
upload. Do not serve the disk under `/storage` or another public URL. Storage
directories and files are accessible only to the application processes that need
them. Mount the same persistent private storage in the web and cleanup
processes.

### 8.2 Upload protocol

Validate authentication, readable request, role, ownership, supplied revision,
and multipart input before starting storage work. These early checks do not
replace the transactional checks. Create and commit a new `file_objects` row in
`STAGING`, with `cleanup_after` one hour after creation. Then begin a
transaction and lock that registry row for update. Confirm that it is still
staging. Hold that row lock while writing the validated file through the private
disk. A cleanup operation must acquire the same lock and therefore cannot delete
an upload that is actively writing. No request row is locked during the file
write. If the write does not complete successfully, roll back the transaction.
The committed staging row makes incomplete storage recoverable.

After the successful file write, lock the owning request row and perform section
5.1's final checks. Insert the attachment metadata, mark the registry row `LIVE`
and clear its cleanup deadline, advance the request revision and update time,
and insert the attachment audit row in the same PostgreSQL transaction. Commit
before returning success. The file is not exposed by an attachment record before
this commit. On a definitive rollback, the staging object remains unreferenced
and eligible for cleanup. On an uncertain commit result, do not delete the file
or assume the metadata was not committed. The recovery operation determines
eligibility from committed registry state. A process interruption leaves either
a committed available attachment or a staging object subject to cleanup. No
business operation relies on a temporary file name that could be shared between
uploads.

### 8.3 Download and removal

Authorize both the parent request and the attachment association before opening
the stored object. A metadata row with a different request ID is treated as
missing. Acquire a shared lock on the parent request and resolve and open the
file while the authorized metadata is available. A removal operation locks the
request for update before removing metadata. On the supported Linux filesystem,
an opened file descriptor remains usable if the file is later unlinked. A
download that opened an authorized object before removal can complete. A
subsequent download cannot find removed metadata. Release the read transaction
after opening the file rather than hold it for the entire response. Missing or
unreadable storage returns the contracted failure instead of an empty successful
download.

Return `Content-Type: application/octet-stream`,
`Content-Disposition: attachment` with an ASCII-safe fallback and RFC 5987 UTF-8
encoded filename, `X-Content-Type-Options: nosniff`,
`Cache-Control: private, no-store`, and the correct content length. Do not
expose the file as an inline HTML or image response. Use an appropriate
streaming response and do not expose the filesystem path. If a stream fails
after headers were sent, terminate the stream and log the failure. Record the
incomplete transfer as an operational failure, since the HTTP status cannot be
changed after headers have been sent.

To remove an attachment, lock and validate the owning draft and revision.
Resolve and lock the `LIVE` registry row, delete the attachment metadata, set
its registry state to `DELETE_PENDING` with `cleanup_after` equal to the
operation time, update the request revision, and add the audit record in one
transaction. Do not unlink the physical file before commit. A rollback preserves
the metadata and the file. A committed removal makes the attachment immediately
inaccessible even if physical deletion has not yet occurred.

### 8.4 Cleanup and recovery

The cleanup command scans due `STAGING` and `DELETE_PENDING` rows in batches of
100, ordered by cleanup deadline and storage key. For each row, acquire a row
lock without waiting for another active operation, recheck its state, deadline,
and lack of attachment references, and remove the corresponding private file if
present. A missing file is equivalent to completed physical deletion. Delete the
registry row and commit only after successful deletion or verified absence. If
deletion fails, retain the row, set its next cleanup time to five minutes later,
and record a safe operational failure. Retry on later scheduled runs. Do not
delete a `LIVE` object or any object referenced by attachment metadata. Do not
scan and delete arbitrary files outside the registry. Unregistered objects
discovered by an operator require inspection, not automatic deletion. A process
crash after unlinking but before registry commit is recovered by the next run.
This protocol maintains visibility and recoverability rather than claiming
atomicity between PostgreSQL and the filesystem.

## 9. Durable notification delivery and scheduled work

### 9.1 Intent creation and mail content

Insert one `PENDING` intent per required recipient within the business
transaction. The initial attempt count is 0 and both the next attempt and
dispatch times are the operation time. Store the recipient's ID and email at
intent creation. The payload contains `requestId`, `title`, `status`,
`occurredAt`, and `reason` (null except for rejection). It is a snapshot of the
event rather than a query of mutable request text at send time. Use the event
occurrence key in section 6.2 and its uniqueness constraint. No live mail or
queue dispatch is needed for the business transaction to commit.

Laravel Rust mailables render a plain-text and HTML notification with the same
meaning. Escape all business data in HTML. Use the following subject and purpose
for each kind. The message contains the request ID, title, recorded state, event
time, and a same-origin absolute detail link constructed from the configured
application URL and the request ID. Rejection also includes the stored reason.
The link grants no access and requires the normal authenticated session and
authorization.

| Kind | Subject | Meaning |
| --- | --- | --- |
| `SUBMITTED` | `Request #<id> submitted` | A request is awaiting a decision |
| `APPROVED` | `Request #<id> approved` | The request was approved |
| `REJECTED` | `Request #<id> rejected` | The request was rejected, with the recorded reason |
| `REMINDER` | `Request #<id> awaiting decision` | A submitted request reached the reminder waiting period |

Do not attach uploaded documents to notifications. Use a stable message
identifier derived from the intent ID and configured sender domain on each
attempt. This is a diagnostic and duplicate-recognition aid, not an external
exactly-once guarantee.

### 9.2 Dispatch and claim

The outbox recovery command finds due `PENDING` rows whose next-attempt and
dispatch times have arrived. Process at most 100 per invocation, ordered by
next-attempt time and ID. Lock candidates with `FOR UPDATE SKIP LOCKED`. Reserve
dispatch by setting `dispatch_after` to two minutes after the current time, then
commit. Dispatch a framework queue job carrying only the stable intent ID after
that transaction commits. A failed dispatch leaves the intent pending and
recoverable when its reservation expires. A process interruption after dispatch
but before any subsequent operation may lead to duplicate jobs. The worker never
relies on queue uniqueness alone to determine business delivery.

The job uses one framework queue attempt and does not independently perform mail
retries. In a short transaction lock the intent and claim only a due `PENDING`
row. For a reminder, first lock the request row and then the intent row, and
recheck that the request is still submitted. If it is no longer submitted, mark
the unclaimed reminder `CANCELLED` and do not send it. A job that finds an
already sent, failed, cancelled, processing, or not-yet-due intent completes
without a send. For an eligible claim, generate a UUID claim token, increment
the attempt count, set `PROCESSING`, set the expiry two minutes in the future,
clear the next-attempt and dispatch times, and commit before external delivery.
Do not hold a database transaction during SMTP I/O. The claim token identifies
the active attempt and prevents a stale completion from overwriting a newer
attempt.

Use a 30-second upper bound on the mail transport operation and a 60-second
framework job timeout. The 120-second claim lease exceeds the job timeout. The
runtime supervisor shall give the worker at least 150 seconds to finish after
termination is requested. A queue job that ends unexpectedly leaves the claim
recoverable. Even if the external server accepts an email and the worker is
interrupted before recording success, a subsequent attempt may send a duplicate.
This is an explicit limitation of external delivery.

### 9.3 Delivery outcomes, retry, and operator recovery

| Outcome | Persisted transition |
| --- | --- |
| Transport accepts delivery | `PROCESSING` to `SENT`, set `sent_at`, clear claim and error state |
| Recoverable failure on attempt 1 | `PROCESSING` to `PENDING`, next attempt and dispatch time five minutes later |
| Recoverable failure on attempt 2 | `PROCESSING` to `PENDING`, next attempt and dispatch time fifteen minutes later |
| Recoverable failure on attempt 3 | `PROCESSING` to `FAILED`, store a safe failure category |
| Permanent delivery failure | `PROCESSING` to `FAILED`, store a safe failure category |
| Expired processing claim | Recover as an interrupted attempt using the same retry or exhausted-attempt rule |
| Reminder no longer eligible before claim | `PENDING` to `CANCELLED`, no transport call |

Finalize an attempt in a new transaction using the matching intent ID,
`PROCESSING` state, and claim token. Clear claim fields on completion or return
to pending. Use error categories `SMTP_TEMPORARY`, `SMTP_PERMANENT`,
`TRANSPORT_UNAVAILABLE`, and `INTERRUPTED`. SMTP 4xx responses, network
timeouts, temporary connection errors, and local capture write failures are
recoverable. SMTP 5xx delivery rejection and invalid permanent transport or
recipient configuration are permanent. The recovery command also scans expired
processing claims, at most 100 per invocation, and rechecks each row under lock.
It must not reset a live claim or overwrite a finalized result. A failed update
after delivery is recovered as an interrupted claim if the result was not
committed. Do not roll back the request or its audit history because a
notification failed.

Automatic attempts are limited to three in one delivery cycle. There is no
automatic replay of `FAILED` or `SENT` intents. An explicit operator command may
requeue one identified `FAILED` intent, reset its cycle count to 0, clear claim
and failure fields, and make it immediately due. It must refuse any other
status, and must cancel instead of requeueing a reminder if its request is no
longer submitted. For reminder retry, lock the request before the intent, as in
the claim operation. Recovery of expired claims may lock only the intent and
leave a pending reminder for the worker to recheck. No operation may acquire a
request lock after locking an existing intent. Record the operator recovery in
structured operational logs without logging secrets or message contents. The
notification status command reports intent ID, request ID, kind, recipient ID,
state, attempt count, next attempt time, and safe last-error category. A queue
failed-job entry is diagnostic information and is not the authority for an
intent's delivery state. Do not use a generic failed-job replay to bypass the
outbox policy.

### 9.4 Reminder and scheduler semantics

The scheduler runs reminder creation, notification recovery and dispatch, and
attachment cleanup once per minute in UTC. These tasks must be safe under
repeated or overlapping invocations. Reminder creation selects submitted
requests whose submission time is at or before the current time minus the
configured waiting period. The default is 86400 seconds in non-demo mode and 60
seconds in demo mode. Create one reminder occurrence per request and recipient,
with the key `first-reminder`. Repeated scans do not create another occurrence.
The command locks the request, checks that it is still submitted and eligible,
then inserts any missing reminder intents for the current Approver accounts in
one transaction. It does not advance the request revision or alter business
state. The uniqueness constraint is authoritative for duplicate suppression.
Scan eligible requests without starving later eligible records, in batches of
100, and process only requests that still lack a required reminder for the
occurrence. No reminder is created after a terminal decision commits.

A terminal decision cancels pending reminder intents in its transaction. A
reminder that has already been claimed can still complete its external delivery
if the decision commits during the send. Do not promise cancellation of an
in-flight external operation. If the claim is later recovered or retried, check
the request state again and cancel an ineligible reminder before another send. A
scheduler interruption or restart does not lose an eligible reminder or pending
intent. The next invocation queries the durable state and resumes processing.
The scheduler records task name, execution time, processed counts, and failures.
There is no second automatic retry system outside this schedule and the bounded
outbox policy.

### 9.5 Mail transports

The demo capture transport stores the rendered subject, recipients, text and
HTML bodies, message identifier, intent identifier, and capture time in a
dedicated private capture directory, not in application logs. Store one JSON
record per intent ID using an atomic publication of a complete file on the local
filesystem. A repeated capture of an already published record for the same
intent is successful without creating a second record. Temporary writes are not
listed as deliveries. The transport does not use the network. The operator can
inspect captured messages with the demo delivery command. Access to the capture
directory is restricted to the local demonstration and its processes.

The deployment SMTP transport uses Lettre with the Tokio asynchronous executor
and Rustls certificate verification, registered as a Laravel Rust custom mail
transport. Require a configured SMTP host, port, sender, and TLS mode
(`starttls` or `implicit`). Require TLS before transmitting credentials or
message content. Do not silently fall back to plaintext, the log mailer, the
demo adapter, or another external service. Username and password are either both
supplied or both absent. Configure a bounded connection and message timeout and
enforce the 30-second total transport bound. Deliver only the single recipient
recorded in each intent. A positive SMTP completion response is acceptance by
the configured service, not a guarantee of mailbox delivery. Preserve the
Laravel Rust mailable and job abstractions and do not delegate retry
responsibility to the SMTP adapter.

## 10. Configuration and process roles

### 10.1 Configuration contract

Resolve configuration once through framework configuration sections and pass
typed values to the relevant components. Validate required settings before
declaring process readiness. The `APP_MODE` and `REFERENCE_` keys are
application-owned. The other settings describe required framework configuration.
Map the settings explicitly in Rust configuration sections if the selected
framework does not read a listed environment key directly. Do not assume a PHP
configuration variable is supported in Laravel Rust.

| Key | Required value or default |
| --- | --- |
| `APP_MODE` | `deployment` by default, or explicit `demo` |
| `APP_ENV`, `APP_DEBUG` | Production runtime environment and debug disabled in both runnable profiles |
| `APP_KEY` | Valid generated framework encryption key, persisted outside the repository |
| `APP_URL` | `http://127.0.0.1:8000` in demo. Explicit canonical HTTPS origin in deployment |
| `REFERENCE_TRUSTED_PROXIES` | Required in deployment, a comma-separated list of one or more ingress peer IP addresses. Unset or empty in demo. See the validation rules below |
| `DB_CONNECTION`, `DATABASE_URL` | `postgres`, explicit connection URL with external credentials |
| `REFERENCE_MIGRATION_DATABASE_URL` | Required by the deployment Compose definition for the explicit migration service only. Supplies that service's `DATABASE_URL` |
| `SESSION_DRIVER`, `SESSION_LIFETIME`, `SESSION_ENCRYPT` | `database`, `120`, `true` |
| `SESSION_SECURE_COOKIE`, `SESSION_SAME_SITE` | Secure enabled in deployment, disabled only for loopback demo, `lax` in both |
| `SESSION_HTTP_ONLY`, `SESSION_PATH`, `SESSION_DOMAIN` | `true`, `/`, unset in both modes. The framework defaults satisfy these requirements |
| `CACHE_STORE`, `QUEUE_CONNECTION` | `database` for both. Use the framework database cache and default database queue |
| `REFERENCE_PRIVATE_STORAGE_ROOT` | Absolute persistent private filesystem directory, not within the public asset root |
| `REFERENCE_MAIL_CAPTURE_ROOT` | Required in demo only, separate private directory |
| `MAIL_MAILER` | `capture` in demo, `smtp` in deployment, both registered custom transports |
| `MAIL_FROM_ADDRESS`, `MAIL_FROM_NAME` | Explicit valid sender, demo uses `reference@example.test` and `Reference Application` |
| `REFERENCE_SMTP_HOST`, `REFERENCE_SMTP_PORT`, `REFERENCE_SMTP_TLS` | Required in deployment, TLS mode as in section 9.5 |
| `REFERENCE_SMTP_USERNAME`, `REFERENCE_SMTP_PASSWORD` | Optional pair in deployment, never present in demo |
| `REFERENCE_REMINDER_AFTER_SECONDS` | Positive integer, default 86400 in deployment and 60 in demo |

Before probing private storage, resolve the public asset root and the private
storage roots, including symbolic links in existing path components. A directory
that has not been created yet is checked against the resolved path of its
existing ancestor. Reject a private root at or below the public root, and reject
identical or nested attachment and capture roots in demo mode. An unresolved
path fails the readiness check. The operator must keep storage separate when
configuring mounts and must not redirect private storage into public assets
while the application is running.

The supplied demo composition uses `http://127.0.0.1:8000`. Direct demo
processes, including isolated integration tests, may use another valid port
on the same IPv4 loopback address. Require a canonical HTTP origin with no
credentials, path, trailing slash, query, or fragment. Reject port zero.
Validate the effective environment, debug setting, session lifetime, cookie
security, HttpOnly attribute, cookie path, absence of an explicit cookie domain,
and SameSite policy in both modes at startup and in `reference:check`.

Read `REFERENCE_TRUSTED_PROXIES` once through typed application configuration.
In deployment, split the value at commas, trim surrounding whitespace from each
entry, and require a nonempty list of literal IPv4 or IPv6 addresses identifying
the ingress peers as seen by the web process. Reject an empty entry, a wildcard,
a CIDR range, a hostname, a port, or an invalid IP address. Reject unspecified
addresses. Normalize each address and accept repeated addresses as one entry.
The operator supplies the actual ingress peer addresses for the deployment. Do
not hardcode a network address or infer trust from the request or an environment
provider. In demo, accept an unset or whitespace-only value and use an empty
trust list. Reject any nonempty value in demo. An invalid or missing required
value fails startup and `reference:check` with a safe diagnostic and a nonzero
exit status. Do not fall back to trusting all peers or silently ignore an
invalid entry.

Use the fixed retry, lease, cleanup, request-size, page-size, and scheduler
policies specified in the respective sections. The runtime definitions configure
the worker and scheduler process roles and supervisor behavior without changing
these business guarantees. Values that differ between environments are external
configuration, not separate code paths for business rules. A mode or
configuration mismatch fails startup with a safe diagnostic and a nonzero exit
status. Do not print configuration secrets or database connection URLs. Do not
require SMTP reachability for the web process to accept a valid business
mutation. Validate the SMTP configuration structure at startup, while actual
SMTP failures remain asynchronous delivery outcomes.

Validate the deployment SMTP host as a DNS host name or an IP address, the port
as a positive decimal TCP port, and the explicit sender address and name before
starting the selected process. Construct the selected TLS transport at startup
without opening a connection. Invalid permanent transport or recipient
configuration must not enter the recoverable delivery retry cycle. Network
reachability, peer certificate validation, and SMTP responses remain delivery
outcomes rather than startup requirements.

### 10.2 Runtime roles and container image

Use a multi-stage container build. The frontend build uses the committed npm
lockfile and produces the Inertia assets. The Rust build uses the committed
Cargo lockfile and selected toolchain. The final Linux image contains the
compiled application, frontend assets, required templates and runtime resources,
and trusted CA certificates. It does not require Cargo, Node.js, Vite, PHP, or
Composer to run. The application executable is `laravel-rust-spa-reference` and
runs from the image's application directory. Run the processes as a non-root
account. Use the same built image for web, queue worker, scheduler, and one-shot
migration and account provisioning operations. PostgreSQL and private file
storage are persistent services or volumes, not data in the application image.

The web role runs the application binary without a subcommand and listens on
port 8000 inside the container. The worker runs the binary with `queue:work`
using the default database queue. The scheduler runs the binary with
`schedule:work`. Use the native worker and scheduler facilities and register the
application commands in the normal Laravel Rust structure. The deployment
supervisor restarts unexpectedly terminated long-lived processes and allows
graceful shutdown. The worker has a shutdown grace period of at least 150
seconds. The PostgreSQL service has its own durable volume. The demo publishes
only the web port on `127.0.0.1:8000`. The deployment makes the web process
available through a configured HTTPS ingress, with trusted forwarding restricted
to that ingress. Configure the ingress to replace incoming client-supplied
forwarding headers with its own connection information. The web process must not
trust forwarding information from other peers. The demo does not trust forwarded
addresses. The database and private storage are not public endpoints. No
independent asset development server runs in the deployed composition.

Configure the native Laravel Rust proxy trust mechanism with the validated list
from section 10.1 before request middleware runs. Explicitly configure an empty
list in demo, rather than relying on platform-specific default trust. Use the
validated addresses in deployment. Treat a proxy configuration error as a
startup failure. The ingress must be the only peer permitted to reach the web
endpoint in deployment. The deployment operator configures this access boundary
and provides the actual peer addresses. When an ingress address changes, update
the external configuration and restart the affected processes. Do not add a
provider-specific ingress implementation. Use the framework-resolved client
address in the sign-in limiter as specified in section 3.2.

Deployment uses distinct PostgreSQL identities for database administration,
schema migration, and application execution. The PostgreSQL image's bootstrap
identity is used only for database administration. It is not a connection
identity of the application. The supplied Compose definition uses the
non-superuser login roles `reference_migrator` and `reference_runtime` for
migration and ordinary application execution respectively. Neither role may
create databases or roles, replicate, or bypass row-level security. The
runtime role must not own the database, schema, tables, or other application
objects, inherit elevated privileges, or be able to assume the migration or
administration role.

In the deployment Compose definition, `POSTGRES_USER`, `POSTGRES_PASSWORD`,
and `POSTGRES_DB` configure PostgreSQL initialization. `DATABASE_URL` is an
explicit connection URL for the runtime role and is used by web, worker,
scheduler, and the ordinary one-shot tool service. The dedicated migration
service maps `REFERENCE_MIGRATION_DATABASE_URL` to its own `DATABASE_URL` and
runs the existing migration command. The privileged connection URL and
bootstrap credentials are not passed to the ordinary application services.
The migration URL is a Compose input, not a new application runtime setting.
Connection credentials are supplied externally. An existing externally
provisioned PostgreSQL deployment uses equivalent role separation and grants.
The demo retains its separate local composition and startup behavior.

## 11. Initialization, operational commands, and readiness

### 11.1 Account provisioning and migrations

Run framework migrations before starting the long-lived processes, using the
`migrate` subcommand. Do not run destructive refresh or reseeding commands
during startup. Create demo accounts through a mode-restricted command
`reference:seed-demo`. The command is idempotent and must not overwrite existing
business records or silently repair an incompatible database. On a fresh demo
database create the following fixed sample identities with password
`ReferenceDemo123!`. These are deliberately public demonstration inputs, not
deployment credentials.

| Email | Display name | Role |
| --- | --- | --- |
| `requester@example.test` | `Demo Requester` | `REQUESTER` |
| `approver@example.test` | `Demo Approver` | `APPROVER` |
| `administrator@example.test` | `Demo Administrator` | `ADMINISTRATOR` |

Hash the demo passwords using the same framework mechanism as deployment
accounts. The command is forbidden in deployment mode. An existing demo account
must match the expected identity, role, demo marker, and password verification.
If it does not, fail with a safe diagnostic instead of modifying the account. Do
not store a plaintext password in the database, log output, or a deployment
configuration. Reserved demo email addresses cannot be provisioned in deployment
mode.

The deployment operator runs
`reference:create-user --email <email> --name <name> --role <role>` and supplies
the password through standard input without echo or command-line exposure.
Require 12 to 72 UTF-8 bytes for a deployment password. Reject duplicate
normalized addresses, reserved demo addresses, unsupported roles, and invalid
inputs. Do not update an existing account. The deployment startup check requires
at least one account for each role, no demo-marked accounts, and no reserved
demo identifiers. Account provisioning and migration are explicit one-shot
operations and do not require the web process. The demo initialization path
checks its own account and mode invariants. The sample has no browser-facing
registration or account administration.

For the supported deployment composition, the operator prepares a dedicated
database and the migration and runtime login roles before running migrations.
The migration role owns the application schema and its objects. It may create
and change those objects as required by the migrations, but it has no cluster
administration privilege. After migrations, grant the runtime role database
connection and schema usage, the required table privileges, and usage of
sequences owned by the runtime tables. Do not grant schema creation, object
ownership, truncation, or privilege delegation to the runtime role. The
runtime role reads the migration registry without changing it. It reads and
inserts users and may update the password and update timestamp through the
existing user provider. It reads, inserts, and updates requests and
notification intents. It reads, inserts, and deletes attachment metadata, and
has the column-level update privilege on the attachment ID required for the
existing row-locking queries. It reads, inserts, updates, and deletes file
registry rows. It only reads and inserts audit records. The framework session,
cache, and database queue tables allow the data operations required by their
native mechanisms, without granting administrative or schema privileges.

The supplied preparation and grant scripts operate on the dedicated
application database. Passwords are set outside the tracked files. Run the
preparation once before the initial migration. Run the grant script after
migrations and before ordinary application commands and process startup.
Account provisioning uses the runtime role and does not require schema
ownership. Subsequent migrations and grants preserve existing business data.
Do not perform a destructive refresh to establish the role separation. These
operations are explicit deployment operations and are not performed by the
web, worker, or scheduler process.

### 11.2 Application commands

| Command | Purpose and result |
| --- | --- |
| `reference:seed-demo` | Provision the fixed demo identities only in demo mode |
| `reference:create-user` | Provision one non-demo account as defined above |
| `reference:reminders` | Create missing eligible reminder intents |
| `reference:recover-notifications` | Recover expired claims and dispatch due intents |
| `reference:cleanup-attachments` | Recover staging and pending-deletion objects |
| `reference:notification-status` | Inspect durable intent state and failure categories |
| `reference:retry-notification <id>` | Explicitly requeue one eligible failed intent |
| `reference:demo-deliveries` | List or inspect captured demo messages from private storage, only in demo mode |
| `reference:check` | Validate mode, configuration, migrations, account invariants, database access, and applicable private storage access |

Use the Laravel Rust console command mechanism. Each command exits 0 when its
defined operation succeeds, including an empty eligible collection, and exits
nonzero on invalid input, an invalid mode, or an unhandled operational failure.
A scan that encounters recoverable per-item failures persists or leaves the
required recovery state and reports their counts and safe categories. It does
not falsely report successful processing of those items. Do not require a human
to run a recovery command after every ordinary failure. The scheduled commands
are the automatic recovery path. Command output must not expose private payloads
or secrets, except for the explicit local demo delivery inspection of invented
sample messages.

### 11.3 Demo startup and inspection

Provide `./scripts/demo.sh` as the documented single startup command after
installing Docker Engine and Compose v2. The script builds the images from the
committed definitions when required, creates or reuses isolated demo volumes and
a locally generated persistent encryption key, starts PostgreSQL, waits for
database readiness, runs migrations and demo provisioning, validates
configuration, and starts the web, worker, and scheduler roles. Do not require
editing an environment file, supplying external service credentials, or
installing Rust or Node.js on the host for this container demonstration. The
initial image and dependency downloads require network access. Keep generated
keys and local data outside tracked files. Use an explicitly named demo
composition with no public database port and a loopback-only web binding.

The script exits successfully only after the required process roles are running,
the web health check succeeds, the migration and account checks pass, and the
storage directories are usable. Report the local URL and the documented sample
identities. The web health route `GET /up` returns 200 with a minimal status
response when the web process can serve requests and reach its database and
private storage. Return 503 when a required readiness check fails. The response
discloses no configuration or account information. Worker and scheduler process
health and actual processing progress are inspected separately from the web
health endpoint. Do not interpret a web 200 as proof of successful SMTP delivery
or scheduled work.

Provide `./scripts/demo.sh status` to inspect the composition and notification
status, `./scripts/demo.sh deliveries` to inspect captured messages,
`./scripts/demo.sh stop` to stop the demo without deleting data, and
`./scripts/demo.sh reset` to stop and remove only the dedicated demo database,
file, capture, and secret volumes. Reset requires explicit selection of that
command and never targets deployment data. A later ordinary startup creates a
fresh demo. Restart without reset preserves requests, attachments, audit
history, intents, captured deliveries, account identities, and the application
key. The demo's 60-second reminder period makes scheduled processing
demonstrable without a test-only business bypass. The user guide shall describe
the three-role workflow, including leaving one request submitted until its
reminder is captured and then deciding it.

### 11.4 Non-demo deployment

Document the container build, creation of persistent database and private
storage, externally supplied application key and connection settings, SMTP
setup, HTTPS ingress, migration, account provisioning, process startup, health
checks, shutdown, and recovery. The non-demo composition never runs demo
provisioning and never publishes a mail capture directory. Persist PostgreSQL
and private storage across container replacement. Back up and restore PostgreSQL
and its associated private file storage as a consistent operational set, with
writes stopped for the documented baseline backup procedure. Preserve the
encryption key separately. After restoration, run the readiness check and allow
the outbox and attachment recovery operations to reconcile their durable state.
This is a provider-neutral single-application deployment, not a
high-availability or disaster-recovery platform.

## 12. Verification requirements

### 12.1 Framework capability gate

Before initial implementation, the implementation-preparation audit shall verify
the selected Laravel Rust version and features and the selected frontend
integration against version-specific source and documentation, with isolated
executable capability checks where source and documentation do not establish the
required behavior. Initial implementation must not begin while a required
capability or contract remains unresolved. The initial implementation shall then
build and exercise the framework's Inertia page rendering and mutation redirect
flow, PostgreSQL transaction and row locking behavior, migrations, database
sessions, password authentication and renewal, CSRF protection, private disk,
database queue, custom mail transport, scheduler, and test mechanisms. Verify
the exact SMTP adapter integration against the selected framework and Lettre
versions. A documented feature alone is not evidence of successful integration.
A missing required mechanism is a design issue to report before silently
replacing it or omitting the requirement. Do not treat an arbitrary PHP API or a
newer Rust framework version as evidence.

### 12.2 Required behavior checks

| Area | Required observations |
| --- | --- |
| Identity and access | Correct sign-in for all three roles, invalid credentials, rate limiting, session renewal and invalidation, CSRF rejection, owner isolation, direct-route and download denial, read-only administrator |
| Browser contract | Initial document, Inertia component names and property shapes, links and form mutations, redirect and error behavior, search, filters, pagination, field validation and conflict feedback |
| Workflow and PostgreSQL | Migrations on empty and current databases, valid creation and transitions, invalid states, role and ownership checks, rejection reason, revision advancement, unchanged state on failed validation, rollback of business data on audit or intent write failure |
| Concurrency | Competing decisions, simultaneous draft edit and submission, simultaneous attachment mutation and submission, stale revision, only one successful mutation with the same revision, no extra success audit or intent |
| Attachments | Accepted and rejected formats and sizes, unsafe names, private download headers, wrong parent, denied access, failed write, rollback after successful write, committed removal, deletion failure and recovery, cleanup concurrent with active upload, preservation of live objects |
| Notifications | Separate durable intents for recipients, commit before dispatch, failed dispatch recovery, duplicate jobs, exclusive active claim, retries at the specified delays, exhausted and permanent failure, explicit retry, expired claim, uncertain completion, no rollback of successful business transitions |
| Reminders | Due and not-yet-due requests, exclusion of decided requests, overlapping scans, restart recovery, one occurrence per recipient, cancellation of unclaimed reminder on decision, state recheck before retry |
| Modes and deployment | No deployment demo account or capture fallback, missing configuration failure, private filesystem and database persistence, reproducible assets and container builds, readiness failure, credential-free ordinary verification |
| Frontend | Role-sensitive controls, reusable forms and validation presentation, request navigation, conflict reload, disabled pending submission, attachment access and administrator audit presentation |

Use PostgreSQL for all tests whose guarantees depend on PostgreSQL constraints,
isolation, persistence, or concurrency. Use the actual database queue in
recovery integration tests and the local capture or controlled local SMTP test
endpoint for mail behavior. Simulate failure through narrowly scoped test
mechanisms rather than introducing production-only failure switches. Use
controlled timestamps in retry and reminder tests, and do not require real
waiting periods or live credentials. Verify the transport's SMTP success and
failure mapping with a local test endpoint. Test the real application boundary,
not only mocked responses. A failing required test fails the verification run.

In addition to the coverage table above, verify the following representative
cases with the actual route or owning operation and the relevant infrastructure.
The stated outcome is the expected result, not an observation that the
implementation has already passed the check.

| Area and input | Expected result |
| --- | --- |
| Matched protected GET, no session, malformed request ID | 302 to `/login` |
| Protected mutation with valid CSRF but no authenticated session | 303 to `/login`, no mutation |
| Authenticated wrong role and missing request, with valid CSRF where required | 403, no resource disclosure or business write |
| Correct role and malformed or out-of-range path ID | 404 |
| Requester addresses another Requester's record, including invalid form input | 404 without validation feedback about that record |
| Authorized draft with invalid required field and valid revision | 303 to the relevant form with errors, no successful write or audit |
| Correct role and owner, valid input, stale revision and invalid lifecycle state | 303 to the authorized detail page with conflict feedback, no write |
| Matching revision and invalid lifecycle state | Same conflict outcome, no write |
| Direct edit of own request after submission | 302 to its detail page with conflict feedback |
| Attachment ID belongs to another parent | 404, no attachment bytes |
| Invalid CSRF on a state-changing route | 403, no authentication or business change |
| Five sequential validly formed failed sign-ins with the same fresh key before any refill | Generic credential errors for all five |
| Next sign-in before a token is replenished | 429 with a positive `Retry-After`, no credential verification |
| One further attempt after the next token is replenished but before sixty seconds | Allowed by the limiter, with the ordinary credential outcome |
| Valid credentials after a token is available | Successful session renewal and reset of the relevant key |
| Independent normalized email/address pair | Independent quota, with the same generic credential error for unknown accounts and incorrect passwords |
| Forged forwarding header from an untrusted peer | The effective client address and limiter key do not change |
| Deployment with a valid nonempty list of ingress peer addresses | Startup and readiness configuration checks accept the list and register only those peers |
| Deployment with the setting unset, blank, or containing an invalid entry | Startup and `reference:check` fail with a safe diagnostic and nonzero exit status |
| Deployment with a request from a listed ingress carrying its replacement forwarding information | Framework-resolved client IP is used for the limiter, and distinct client IPs have distinct quotas for the same normalized email |
| Deployment with a request from an unlisted peer carrying forged `Forwarded` or `X-Forwarded-For` headers in an isolated test | Framework ignores the untrusted forwarding information and uses the connection address. The limiter key cannot be changed through the forged headers |
| Demo with the setting unset or whitespace-only, including forged forwarding headers | Empty trust list. Forwarding information does not change the connection address or limiter key |
| Demo with a nonempty trusted proxy setting | Startup and `reference:check` fail with a safe diagnostic and nonzero exit status |
| Database cache failure while evaluating the limiter | Safe 500, no authentication bypass |
| Multiple attachments with equal creation times | Ascending ID tie-break, with no inaccessible attachment returned |
| Invalid page, status, or nonexistent audit filter | 400, no broadened collection |
| Empty authorized filtered list and page beyond last page | Empty result with total 0 and lastPage 1, redirect beyond last page using the same filters |
| Two concurrent decisions with the same revision | Exactly one committed terminal decision, one decision audit, and the required intent per recipient |
| Audit or intent insertion fails during a transition | Request, revision, audit, and intent writes all roll back |
| Upload writes a file but the final draft check fails | No available attachment, staging object remains recoverable |
| Removal commits but physical deletion fails | Attachment is unavailable, registry row remains eligible for recovery |
| Concurrent or duplicate jobs for an already claimed or sent intent | No second active claim or completed-intent delivery |
| Recoverable delivery failures on claims one, two, and three | Retry after five and fifteen minutes, then durable `FAILED`, with business state unchanged |
| Decision commits before an eligible reminder can be claimed | No new reminder delivery for the decided request |
| Deployment PostgreSQL initialized with the supplied composition | Distinct administration, migration, and runtime identities. Migrations and ordinary application operations succeed using their respective identities |
| Runtime connection privileges in deployment | No superuser, role creation, database creation, replication, row-level security bypass, elevated role membership, object ownership, schema creation, truncation, audit update or deletion, or migration registry modification. Required business and framework data operations succeed |
| Repeated deployment migrations and runtime grants | Existing accounts, requests, audit records, and notification intents remain unchanged. No migration is pending |
| Deployment URL with a path, query, fragment, credentials, missing host, invalid port, or a non-HTTPS scheme | Startup and `reference:check` fail with a safe diagnostic and nonzero exit status |
| Session encryption disabled in either mode | Startup and `reference:check` fail with a safe diagnostic and nonzero exit status |

For tests of failure precedence, use valid inputs for conditions not being
tested and arrange the competing failures in the same request. For the native
limiter tests, use a fresh key and a controlled sequence with measured times
relative to depletion and replenishment. A test must not interpret the start of
a wall-clock minute as a reset. Verify session renewal and invalidation, the
database-backed state, and the actual HTTP outcomes rather than testing only
frontend behavior. The application integration suite owns these assertions even
when the earlier framework capability check has established the availability of
the native mechanisms.

### 12.3 End-to-end acceptance

The acceptance exercise starts a clean local demo and signs in as the Requester,
creates and edits a draft, attaches and downloads a permitted file, submits it,
and verifies the submitted state and the captured approval notification. Verify
that an unauthorized account cannot access the draft or mutate a submitted
request. Sign in as the Approver and approve one request and reject another with
a reason. Inspect the corresponding captured notifications. Leave an additional
request submitted until the demo reminder is captured, verify that later scans
do not duplicate the reminder, and then decide the request. Sign in as the
Administrator and verify the request and audit history with no mutation
controls. Stop and restart the demo and verify that its business records,
attachments, audit history, and capture records remain available. Verify that
the explicit reset affects only demo state. Report the actual results and
limitations of this exercise.

The initial implementation shall also pass dependency installation from the
committed lockfiles, Rust formatting, Clippy, compilation and tests, frontend
formatting, lint, TypeScript checking, frontend tests, production asset build,
Rust release build, container build, migration verification, and repository
scope and publication checks. CI runs without production credentials. The
implementation policy shall define the repository's concrete development and
validation conventions. This document fixes what must be verified without
prescribing private test helper names or replacing the policy.

## 13. Design boundaries

The detailed design does not define a public REST API, arbitrary workflow
definitions, user-management screens, a distributed transaction mechanism,
direct public file access, additional mail channels, a cloud deployment, or a
new application framework. The supported baseline remains the scope in the
requirements and basic design. Its limitations include a pre-1.0 framework, a
single relational database and shared private filesystem, and possible duplicate
external email after uncertain delivery. The reference does not provide malware
scanning, security certification, high-availability orchestration, or an
exactly-once mail guarantee. Document these limitations without claiming that
unimplemented future features are available.
