# Basic design: a Laravel Rust SPA reference application

## 1. Purpose and authority

This document defines the system composition, runtime boundaries, component
responsibilities, data and control flow, persistence model, and architectural
invariants of `laravel-rust-spa-reference`. The required behavior and supported
scope are defined in [REQUIREMENTS.md](REQUIREMENTS.md). This design realizes
those requirements without introducing a separate frontend API architecture or
an independent business service.

The detailed design shall define implementation-significant decisions that
refine these boundaries, including the concrete browser-facing contract, data
schema, concurrency and recovery rules, notification delivery and reminder
semantics, and file handling. The implementation policy shall define development
and maintenance rules. Neither document may override the requirements or the
invariants established here. Each normative decision shall have one
authoritative location.

The reference is a single application with identifiable business
responsibilities. It uses the native mechanisms of Laravel Rust wherever they
satisfy the required behavior. Framework-specific API names, feature flags, and
exact dependency versions are determined against the selected supported release
before implementation. The design does not assume that Laravel PHP APIs are
available in Rust.

## 2. Design principles

- The server owns application routes, authentication, authorization, validation,
  and business decisions. React renders the Inertia pages and manages
  presentation and form interaction.
- One application codebase provides web, queue, and scheduled processing.
  Processes may run separately without becoming independent business services.
- PostgreSQL is the authoritative store for relational business state. Business
  changes, required audit records, and required notification intents are
  committed within one local transaction when they belong to the same operation.
- External file and mail operations are not part of the database transaction.
  Their failures have explicit recovery boundaries.
- Domain and application responsibilities are separate from presentation and
  infrastructure configuration. Ordinary framework mechanisms remain visible.
- Local demonstration and non-demo deployment use the same application behavior
  and contracts. Differences are explicit configuration, sample accounts, and
  local infrastructure provisioning or adapters.
- Future extensions do not introduce current infrastructure or public interfaces
  without a current requirement.

## 3. Runtime architecture

```text
Browser (React + TypeScript, Inertia)
                 |
          HTTP / HTTPS
                 |
       Laravel Rust web process
         |       |         |
         |       |         +---- Private persistent file storage
         |       |
         |       +-------------- PostgreSQL
         |                       business records, audit, intents,
         |                       framework sessions and queue state
         |
         +---- Built frontend assets

Laravel Rust scheduler ----> PostgreSQL ----> Laravel Rust queue worker
        |                         ^                    |
        +---- Reminder and       |                    +---- Laravel mail
              notification       |                           |
              recovery commands  +---- Delivery status      +---- Local capture
                                                             or configured SMTP
```

The web process serves the initial application document, built frontend assets,
Inertia responses, and authorized attachment downloads. Ordinary Inertia
navigation uses the same application origin and server routes. The web process
is not an independently deployed BFF forwarding requests to another business
backend.

The scheduler executes application commands and the worker consumes jobs through
the Laravel Rust queue mechanism. Both use the same application code,
configuration model, database and relevant persistent storage as the web
process. Their process boundaries exist for independent operation and recovery,
not for ownership of separate business data.

The supported deployment uses a container image containing the compiled Rust
application and built frontend assets. The web, worker, and scheduler processes
run from that image with distinct execution roles. PostgreSQL and the private
filesystem storage are persistent. Node.js is a development and asset-build
dependency, not a separate runtime business server. PHP and Composer are not
runtime prerequisites.

## 4. Repository composition and ownership

The repository contains one Laravel Rust application with an Inertia frontend.
Its source, resources, migrations, configuration, commands, and tests shall
follow the documented application structure of the selected Laravel Rust
release. The structure below identifies ownership rather than imposing
speculative framework-specific paths.

| Area | Responsibility |
| --- | --- |
| Rust application | Application bootstrap, web routes, middleware, handlers, business operations, persistence, jobs, scheduled commands, and infrastructure integration |
| Frontend resources | React and TypeScript Inertia pages, shared layouts, forms, presentation components, and frontend tests |
| Database migrations and initialization | Business schema, framework persistence tables, and explicit account provisioning |
| Application configuration | Environment-specific settings, provider selection, session, database, storage, mail, queue, and scheduler settings |
| Tests | Unit, HTTP feature, PostgreSQL integration, frontend, contract, and end-to-end checks |
| Container and local startup definitions | Reproducible build, runtime processes, persistent volumes, local demonstration, and operational commands |
| `doc/` | Requirements, design, implementation policy, contracts, and user, development, deployment, and operations documentation |
| `.github/workflows/` | Credential-free continuous integration |

Cargo and frontend dependency lockfiles shall be committed. The selected
toolchain, dependency versions, and framework-specific paths shall be documented
as part of the completed implementation. The final README describes the
implemented baseline and presents the local demonstration first.

## 5. Application components and dependencies

| Responsibility | Owned behavior |
| --- | --- |
| Identity and access | Persisted accounts and roles, sign-in and sign-out, session handling, and reusable authorization checks |
| Requests | Request creation, draft editing, ownership, listing, filtering, searching, and submission |
| Approvals | Approval queue, authorization to decide, approval and rejection, and decision information |
| Attachments | Upload validation, private file storage, metadata, download authorization, and removal from drafts |
| Audit | Recording required business operations and providing read-only administrative history |
| Notifications | Durable notification intent, recipient resolution, queued delivery, retry and failure observation |
| Scheduling | Identification of eligible pending requests, reminder intent creation, and recovery of outstanding notification work |
| Presentation | Inertia page responses, frontend pages, form feedback, navigation, and role-sensitive display |
| Infrastructure | PostgreSQL connections, private storage, mail transport, framework configuration, and structured logging |

Web handlers authenticate and authorize the caller, validate input, invoke the
responsible business operation, and return the contracted response. Business
operations own transaction boundaries and state changes. They use framework
models or database access and the necessary audit and notification
responsibilities in process. The audit and notification responsibilities do not
perform independent commits for changes belonging to a business transaction.

Jobs and scheduled commands invoke the relevant application operations directly.
They do not issue HTTP requests to the same application merely to reuse business
behavior. Infrastructure adapters and framework configuration supply
persistence, file access, and mail capabilities. Business rules do not depend on
a frontend component, container topology, or cloud-specific representation.

Shared UI components remain independent of request-specific business rules where
practical. Reuse shall not introduce a generic workflow engine or a second
application framework.

### 5.1 Dependency direction and composition

Web handlers, queue jobs, and scheduled commands are entry points into the
application. They depend on the business operations they invoke. Business
operations use the owning persistence, audit, and notification responsibilities
within the application. The composition root supplies framework configuration
and infrastructure access. React consumes the browser-facing contract rather
than database models or storage keys.

```text
Inertia pages -> web handlers -> business operations
                                    ^     |
Queue jobs -------------------------+     +-> persistence and audit
Scheduled commands -----------------+     +-> notification intent
                                          +-> private storage boundary
Notification delivery -----------------------> mail transport
```

Request operations own the lifecycle and revision of a request. Approval
operations act on that same request and do not own an independent decision
service. Attachment operations use the owning request's consistency boundary.
Audit recording and notification intent insertion participate in the caller's
transaction. The notification worker owns delivery processing, not the request
lifecycle. The scheduler selects eligible work and invokes the application
operations that own it.

Infrastructure-specific connection settings and transport configuration remain
at bootstrap and infrastructure boundaries. Business operations can use native
Laravel Rust database and application facilities directly when those facilities
express the required semantics. This dependency direction does not require
additional interfaces or a separate domain framework for every component.

### 5.2 Identity and access

The account and session responsibilities establish the identity used by the
application. Account provisioning is an operator operation. The browser cannot
assign a role or select an owner through submitted data.

The identity responsibility verifies credentials and maintains the authenticated
session through the framework. Authorization uses the persisted identity and
role. The request and attachment operations apply ownership and lifecycle
restrictions to the relevant records. These operations do not trust a role or
permission decision supplied by a page component.

The authentication and authorization boundaries are defined in section 7.
The detailed design specifies the exact session and request protection rules.

### 5.3 Requests

The request responsibility owns the request record, including its owner,
content, lifecycle, revision, and associations with attachments and decisions.
It provides the authorized list, detail, creation, draft editing, and submission
operations. Search and filtering operate on the readable collection.

A request is created by a Requester and remains editable only while it is an
owned draft. Submission ends the editable period. The request responsibility
coordinates the audit and notification intent writes that belong to these
operations. It does not deliver mail or expose the underlying database model as
a browser contract.

### 5.4 Approvals

The approval responsibility provides the submitted-request queue and the
operations that approve or reject a request. An Approver acts on the current
request record rather than a separate workflow instance. The decision belongs
to that request and uses its revision and consistency boundary.

The decision operation owns the transition to a terminal state and records the
actor and time, together with a reason for rejection. It coordinates the
required audit, decision notification, and cancellation of pending reminders
within the transaction. The worker handles any external delivery separately.

### 5.5 Attachments

The attachment responsibility owns metadata, file acceptance, authorized
retrieval, and removal. Metadata identifies the owning request and the private
storage object. The filesystem stores the bytes, while PostgreSQL determines
whether a file is available to the application.

Adding or removing an attachment is a mutation of the owning draft. It uses the
same revision and transaction boundary as other draft operations. Recovery of
physical storage is distinct from a change to business state. Section 10
explains this distinction. The detailed design specifies the storage protocol.

### 5.6 Audit

The audit responsibility records committed business mutations and provides the
read-only administrative history. The owning business operation supplies the
actor, operation, request, resulting revision, state, and relevant changed data.
The audit write participates in the transaction of that operation.

The administrative read path queries the persistent audit records. It does not
reconstruct historical changes from current request data or operational logs.
Section 12 describes the audit and diagnostic boundaries.

### 5.7 Notifications and scheduling

The notification responsibility owns the durable delivery intent and the
transition of that intent through dispatch, claim, delivery, and recovery. The
business operation determines that a notification is required and records its
intent. The queue worker owns the subsequent delivery attempt and its result.

The scheduling responsibility selects work from persistent eligibility and
recovery state. It invokes the reminder, dispatch and recovery, and attachment
cleanup operations. It does not own a separate copy of the business lifecycle
or introduce another mail retry mechanism. Section 11 describes these flows.

## 6. Browser-facing architecture

### 6.1 Navigation and page composition

The initial request renders the application document and the selected Inertia
page. Subsequent ordinary navigation uses Inertia visits against server-owned
routes. React resolves and renders the page component using server-provided
properties. Browser history and direct page access remain consistent with the
server route and authorization rules.

The application includes the following page groups:

| Page group | Intended access and behavior |
| --- | --- |
| Sign-in | Unauthenticated users enter credentials and obtain a session after successful authentication. |
| Request list and detail | Requesters see their own records. Approvers see submitted or decided records. Administrators see all records. |
| Draft creation and editing | Requesters create drafts and edit their own drafts. |
| Approval queue and decision | Approvers inspect pending requests and record authorized decisions. |
| Attachments | Authorized users inspect and download files. Requesters manage attachments on their own drafts. |
| Administrative audit | Administrators inspect request state and read-only business history. |

The server performs pagination, state filtering, and title search over the
records the caller may access. Page data contains only the fields and actions
appropriate to that caller. Shared page data may include the authenticated
identity, role, and feedback, but never credentials, password hashes, or session
secrets. Frontend controls reflect permissions and state without replacing
server-side enforcement.

### 6.2 Forms and responses

Forms use the Inertia integration and server-side input validation. Successful
mutations return a navigation response appropriate to the resulting page rather
than requiring a parallel JSON API. Validation failures preserve eligible input
and display field-specific feedback. Sensitive values are not repopulated. State
conflicts display an actionable message and a way to reload the current record.

Attachment downloads use an authorized HTTP response suitable for binary content
rather than embedding file content in Inertia page properties. Unauthenticated,
forbidden, missing, conflict, and infrastructure failure outcomes remain
distinguishable. Exact routes, methods, parameters, fields, page identifiers,
response status and redirect semantics, and error representations belong to the
browser-facing contract. No independently routed client or public REST API is
introduced.

### 6.3 Role-specific navigation and shared presentation

The common application layout presents the signed-in identity, role, navigation,
feedback, and sign-out action. Requesters navigate from their own request list
to creation, draft editing, and detail pages. The detail page provides
attachment management and submission only while the request is an authorized
draft. Approvers navigate from the pending queue to the detail page and its
decision controls. Administrators navigate from the request list to the detail
page or the read-only audit history. A direct visit or reload reconstructs the
screen from the authorized server response.

Shared components cover layout, navigation, text and file inputs, form errors,
loading and pending states, tables, pagination, and feedback. Feature components
retain knowledge of the request lifecycle and its actions. The application
derives visibility from server-provided permissions and state, uses accessible
controls, and presents validation, conflict, and unexpected failure outcomes
separately. Shared components do not maintain a second authorization model. The
page properties and navigation contract belong to section 4 of the detailed
design.

### 6.4 Requester screens

| Screen | Responsibility |
| --- | --- |
| Request list | Display the caller's requests with title search, state filter, and pagination |
| Create draft | Accept the initial title and description |
| Edit draft | Display the editable fields and the current revision |
| Request detail | Display the content, state, decision, attachments, and permitted draft actions |

The Requester navigates from the list to creation or detail. A successful
creation or edit leads to the detail page. Submission ends draft editing and
attachment management, while the authorized read and download paths remain
available. A stale form leads to the contracted conflict outcome rather than
an automatic replay of the mutation.

### 6.5 Approver screens

| Screen | Responsibility |
| --- | --- |
| Request list | Display submitted and decided requests within the readable collection |
| Approval queue | Display eligible submitted requests in the specified order |
| Request detail | Display the request and attachments, with decision controls for eligible requests |

The queue is a view of the request collection, not a separate persisted task
list. Approving or rejecting operates on the selected request and its current
revision. A decided request remains readable but is no longer eligible for a
new decision. The page presents the recorded outcome rather than relying on
local frontend state to establish the decision.

### 6.6 Administrator screens

| Screen | Responsibility |
| --- | --- |
| Request list and detail | Read all requests and their authorized attachment metadata and content |
| Audit history | Read persisted business operations with filtering and pagination |

The Administrator has a read-only view of the workflow. The absence of mutation
controls reflects the server permission model. Direct requests to mutation
routes remain subject to server authorization. No account-management screen or
workflow administration interface is part of the sample.

### 6.7 Browser contract and screen reconstruction

The server is the authority for routes, page properties, permissions, form
validation, and operation results. A direct page request and an Inertia visit
represent the same authorized page. Reloading or revisiting a supported URL
reconstructs that page from server-provided data.

The browser owns transient form and presentation state. It does not derive
business authorization from cached user data or maintain a second persistent
request model. Filter and pagination state belongs to the URL. The detailed
design defines the browser contract, including the behavior of failed requests,
form redirects, conflict feedback, and binary downloads.

## 7. Authentication and authorization

Laravel Rust session authentication, password hashing, and request protection
are the primary mechanisms. Accounts and role assignments are persisted in
PostgreSQL. The session uses the framework's database-backed session mechanism
so that authentication is not tied to an individual web process. Authentication
establishes a server-controlled identity, and sign-out invalidates the
authenticated session. Session renewal at authentication and secure cookie and
cross-site request forgery behavior shall be defined in the detailed design and
verified against the selected framework release.

The web boundary checks authentication and the business operation checks the
applicable role, ownership, and current business state. Collection queries are
restricted before records are returned. Individual access checks apply equally
to direct page visits, mutations, and downloads. Authorization is repeated where
current state affects permission inside the consistency boundary of a mutation.

| Operation | Requester | Approver | Administrator |
| --- | --- | --- | --- |
| List and read requests | Own requests | Submitted and decided requests | All requests |
| Create a draft | Allowed | Not allowed | Not allowed |
| Edit or submit a draft | Own drafts only | Not allowed | Not allowed |
| Add or remove attachments | Own drafts only | Not allowed | Not allowed |
| List or download attachments | Own requests | Submitted and decided requests | All requests |
| Approve or reject | Not allowed | Submitted requests not owned by the actor | Not allowed |
| Inspect administrative audit history | Not allowed | Not allowed | Allowed |

The demo provisions distinct sample accounts with the same password verification
and authorization mechanisms as non-demo accounts. Sample credentials are not a
separate authentication bypass. Non-demo initialization provisions accounts
explicitly and does not create or accept the fixed demo accounts. Local
demonstration data and configuration must not be reused as a non-demo deployment
database or identity source.

### 7.1 Authentication and session flow

A guest opens the sign-in page and submits credentials through the web
middleware. The application verifies credentials against persisted accounts,
establishes a renewed session on success, and navigates to the request list. On
failure it presents the contracted credential or rate-limit outcome without
exposing account existence. The session cookie identifies a database-backed
session, and protected requests obtain identity and role from server-side state.
Sign-out invalidates the authenticated session and returns the browser to
sign-in.

A missing or expired session leads to the sign-in page without replaying a
business mutation. Cross-site request forgery protection applies to
state-changing browser operations. The non-demo ingress trust boundary
determines which forwarded connection information the server may use. The exact
session, rate-limit, source-address, and response semantics belong to sections 3
and 4 of the detailed design.

### 7.2 Session and request flow

```text
Guest browser
  -> sign-in form
  -> web request protection and input validation
  -> database-backed sign-in limiter
     -> exhausted quota: rate-limit response
     -> available quota: credential verification
        -> failure: record failed attempt and return credential error
        -> success: clear limiter, establish renewed session, open list

Authenticated browser
  -> session and CSRF middleware as applicable
  -> persisted identity and role
  -> authorized application operation
  -> contracted page, redirect, or download
```

A denied sign-in attempt cannot establish an authenticated session. The
limiter is shared through database-backed state. A limiter failure follows the
unexpected-failure contract. The source address is obtained through the
framework under the configured ingress trust boundary.

Sign-out invalidates the authenticated session and renews the request protection
state. The browser does not use an access token kept in its own storage as an
alternative identity source. The precise order of request evaluation and the
rate-limit mechanism are owned by the detailed design.

### 7.3 Collection and resource authorization

Collection authorization restricts which requests can be listed or selected.
Individual authorization applies the same readable boundary to direct page
visits and attachment retrieval. An attachment is accessed through its owning
request, not through a storage key supplied by the browser.

Mutation authorization further restricts the actor, ownership, and lifecycle
state. Those checks remain necessary after the page has been rendered because
another operation can change the request before the form is submitted. The
business operation repeats the relevant checks within its transaction.

The response distinguishes coarse role denial, an unreadable resource, invalid
input, and a conflict involving a readable record. The detailed design owns the
precedence and exact response for those conditions. This separation prevents
resource details from being disclosed by a failure response.

## 8. Persistence model

PostgreSQL stores application records and the persistent framework state needed
by the supported application. The following model identifies logical entities
and relationships. Exact table and column names, types, constraints, indexes,
migrations, and framework table definitions belong to the detailed design.

| Entity | Principal data and relationships |
| --- | --- |
| User | Identity, sign-in identifier, password hash, and one of the sample roles |
| Request | Identity, owner, title, description, state, creation and modification times, submission time, concurrency revision, and decision information where present |
| Attachment | Identity, owning request, generated private storage key, original display name, validated file metadata, and creation time |
| Audit record | Identity, request, operation, acting identity, occurrence time, and relevant business change |
| Notification intent | Stable identity, request, notification kind, intended recipient, durable delivery state, attempt and recovery information, and a key identifying the business occurrence |
| Framework persistence | Sessions, database queue records, and any framework state required by the selected supported mechanisms |

A user owns requests. Each request may have multiple attachments, audit records,
and notification intents. Referential constraints protect the association of
dependent records with the corresponding business object. The relational model
does not store attachment bodies. Role and state values are constrained to the
supported values. A request has at most one terminal decision. Notification
uniqueness distinguishes the business occurrence and intended recipient so that
independent recipients can be processed and recovered separately.

A request revision supports optimistic concurrency checks for mutations that
depend on a previously observed request state. The revision is part of the
business model rather than a frontend-only timestamp. Migrations create both
business and required framework tables. Initialization and migrations are
repeatable without resetting ordinary persisted data.

### 8.1 Logical relationships

```text
User ---- owns -----------------> Request
User ---- may decide -----------> Request
Request - contains -------------> Attachment
Attachment ---------------------> Private file object
Request - has ------------------> Audit record
User ---- acts in --------------> Audit record
Request - has ------------------> Notification intent
User ---- receives -------------> Notification intent
```

The request record is the authority for the current lifecycle and decision.
Attachment metadata describes an available private file. A separate file object
registry supports recovery before publication and after removal. Audit records
represent committed historical operations. Notification intents represent
required external delivery rather than an additional source of business state.

Framework-managed sessions, queue records, and database cache state share the
PostgreSQL infrastructure but have their own responsibilities. Their contents do
not replace the application-owned request, audit, and notification records.

### 8.2 Persistence and migration ownership

Application migrations establish the logical business relationships,
constraints, and indexes defined in the detailed design. Framework migrations
establish the persistent infrastructure tables used by the selected framework
configuration.
The application uses those tables through the responsible mechanisms.

Initialization does not discard existing requests, attachments, audit records,
or notification intents. The explicit demo reset is a different operational
procedure. A migration failure prevents the affected composition from becoming
ready. The detailed design owns the actual schema and migration behavior.

## 9. Business lifecycle and consistency

```text
                      approve
                  +------------> APPROVED
                  |
DRAFT -- submit --> SUBMITTED
                  |
                  +------------> REJECTED
                       reject
```

Creation establishes a draft and its owner. Draft edits and attachment changes
remain within the draft state. Submission freezes editable content and
attachments. Approval or rejection records the acting Approver and decision
time. Rejection requires a reason. Terminal states cannot be reopened through
this workflow.

The business operation performs the required authorization and state checks,
verifies the expected revision for existing request mutations, and applies the
change under one PostgreSQL transaction. State, revision, required audit
information, and required notification intent are written together. A failed
check or failed database write rolls back the operation. Successful completion
is reported only after commit. Duplicate or conflicting attempts do not create a
second successful state transition, audit record, or notification intent.

Mutations to a request and its attachments share a concurrency boundary on the
owning request. An attachment change cannot become available after a conflicting
submission has frozen the request. The detailed design shall define the precise
revision check and locking sequence, including how attachment mutations advance
the revision and how concurrent operations and stale forms are reported.
Authorization is not based solely on a state read before the transaction.

### 9.1 Operation flows and transaction ownership

Draft creation validates the input, establishes the request and initial
revision, and records the creation audit in one transaction. Draft editing
validates the current owner, state, and revision and records the updated content
and audit in one transaction.

Submission checks the draft and freezes its editable data. The submission
transaction persists the new state, revision, audit, and notification intents
for the approval role. The Approver's decision transaction checks the current
submitted state and revision, records the decision and audit, and persists the
Requester's notification intent. A rejection includes the required reason. Both
transitions report success only after the database commits. The outbox worker
delivers notifications independently of the web response.

```text
Browser mutation
  -> authentication, authorization and validation
  -> business operation
     -> PostgreSQL transaction
        -> current request checks and state change
        -> required audit and notification intent
     -> commit
  -> contracted Inertia response

Committed intent -> recovery and queue dispatch -> worker -> mail
```

An attachment mutation changes the same request revision and participates in the
same request consistency boundary. Physical storage is handled separately under
the recovery protocol in section 10. Sections 4 and 5 of the detailed design own
the exact evaluation and transaction sequence, and sections 8 and 9 own the file
and notification recovery semantics.

### 9.2 Ordinary page and draft flow

```text
Browser
  -> web middleware
  -> identity and access checks
  -> authorized request query or draft operation
     -> PostgreSQL query or mutation transaction
  -> Inertia page or contracted redirect
  -> browser
```

A read operation obtains the authorized view without creating a business audit
record or advancing the revision. Creation assigns the owner from the session
and persists the initial request and creation audit. Editing checks the
current draft and expected revision before changing the content and recording
its audit. Both mutations return their successful outcome only after commit.

### 9.3 Submission flow

```text
Requester submits the draft and observed revision
  -> web request evaluation
  -> request operation
     -> begin PostgreSQL transaction
     -> lock the request and recheck access, revision and state
     -> transition to SUBMITTED and advance the revision
     -> record the submission audit and notification intents
     -> commit
  -> contracted detail redirect

Committed intents -> recovery and dispatch -> worker -> mail transport
```

The submission freezes the draft and its attachments. The business transaction
includes the required notification intents for the approval role. A failure to
persist the required audit or intent prevents the transition from committing.
A later mail failure does not change the submitted state.

### 9.4 Decision flow

```text
Approver submits the decision and observed revision
  -> web request evaluation
  -> approval operation
     -> begin PostgreSQL transaction
     -> lock the request and recheck access, revision and state
     -> record APPROVED or REJECTED and advance the revision
     -> record the decision audit and notification intent
     -> cancel pending reminder intents
     -> commit
  -> contracted detail redirect
```

Rejection supplies the reason required by the contract. The decision transaction
records one terminal outcome. A competing decision or other stale mutation
cannot create a second successful transition. Cancellation affects pending
reminders. An external send that was already claimed may complete under the
recovery semantics in the detailed design.

### 9.5 Concurrent mutations

The request revision records the version observed by the caller. PostgreSQL
row locking establishes a consistency boundary for the final checks and writes.
A mutation that observes a stale revision or disallowed current state does not
apply a partial change or produce a success audit or notification intent.

| Competing operations | Required architectural outcome |
| --- | --- |
| Draft edit and submission | Only one can commit using the same observed revision |
| Two terminal decisions | Only one can commit the terminal transition |
| Attachment mutation and submission | Attachment metadata and submission cannot both commit with the same revision |
| Mutations on unrelated requests | No application-wide request lock is required |

The browser presents the conflict result and lets the caller inspect the
current record. The server does not automatically repeat a stale mutation. The
exact failure precedence, revision advancement, and transaction sequence are
specified in the detailed design.

## 10. Attachment storage and consistency boundary

The application uses Laravel Rust storage mechanisms with a private persistent
filesystem disk. Storage keys are generated by the application and are
independent of the original filename. The filesystem is not served as a public
attachment directory. All downloads resolve an authorized metadata record before
opening its stored content.

Upload validation occurs before an attachment is made available. A file is
written to private storage and the business transaction establishes the metadata
and audit record only after successful storage and a valid current draft state.
A failed or conflicting database operation must not leave an available
attachment. Cleanup or recovery handles unreferenced stored objects. The
original filename is retained as display metadata, not used as a storage path.

Removal makes the attachment inaccessible through its metadata and records the
business operation consistently in PostgreSQL. Physical deletion occurs outside
that transaction and must be recoverable if it fails. The removal path must not
delete the only valid stored object while its metadata remains available after a
rolled-back transaction. Cleanup shall not remove files referenced by valid
metadata or an upload still in progress.

The detailed design shall specify accepted file types and sizes, validation and
safe download headers, storage keys, temporary and final object handling,
cleanup eligibility and retry behavior, and the precise ordering for upload,
removal, submission, and failure recovery. Filesystem and database consistency
is not represented as a distributed ACID transaction.

### 10.1 Upload and publication

```text
Authorized draft and validated file
  -> committed staging registry record
  -> lock staging object and write private file
  -> lock request and recheck current draft and revision
  -> publish metadata, mark object live, advance revision, record audit
  -> commit
```

The staging registry permits recovery if a process stops before publication.
The file write does not hold the request lock. The final business transaction
establishes availability only after successful storage and current draft checks.
If it fails, the unreferenced staging object remains recoverable. An uncertain
commit result is resolved from durable state rather than immediate deletion.

### 10.2 Download and removal

The download path resolves the readable request and attachment association
before opening the file. It opens the object under the prescribed read
boundary and streams it as an authorized download. The database transaction
does not remain open for the entire transfer.

```text
Authorized removal
  -> lock owning request and live registry object
  -> remove metadata and mark object for deletion
  -> advance revision and record audit
  -> commit
  -> scheduled physical cleanup
```

Committed removal hides the object immediately through the metadata boundary.
Physical deletion may complete later without exposing the removed attachment.
The detailed design specifies file access, response headers, and locking.

### 10.3 Storage recovery

The cleanup operation uses the persistent registry to identify eligible objects.
It rechecks the registry state and metadata association under the required lock
before removing a file. An active upload or referenced object is outside its
cleanup scope. Failed physical deletion remains recoverable through later
scheduled execution. The application does not use arbitrary directory scans as
its ordinary recovery mechanism.

## 11. Notification delivery and scheduled work

### 11.1 Durable notification intent

Submission creates notification intent for the approval role. Decisions create
intent for the Requester. The application records the intent in a transactional
outbox in PostgreSQL as part of the business transaction. The outbox is
application state, not the queue transport. A callback that dispatches a job
after commit is not sufficient as the sole durable record of required delivery
because the dispatch can fail after the database commit.

A notification recovery command finds committed intents that require processing
and dispatches Laravel Rust jobs through the PostgreSQL-backed queue. Jobs refer
to stable intent identities and process the corresponding durable state. The
recovery path must handle interruption between commit and dispatch, dispatch and
execution, and job completion and recording of the delivery result. A successful
business transition does not depend on synchronous SMTP delivery.

The worker coordinates attempts using durable intent state and a claim or
equivalent concurrency mechanism. Repeated dispatches or concurrent jobs must
not independently process an already completed intent. Delivery uses Laravel
Rust mail support. Recoverable errors are retried according to the documented
policy and exhausted failures remain observable. If an external mail server
accepts a message before a worker records success, a subsequent attempt may
duplicate the external delivery. The reference does not promise exactly-once
SMTP delivery.

The detailed design shall specify recipient resolution, intent identities and
uniqueness constraints, claim and recovery semantics, attempt limits and retry
delays, mail contents, failure records, and operator inspection and recovery. It
shall ensure that the queue retry policy and the durable intent retry policy do
not create independent unbounded retry loops.

### 11.2 Reminders and scheduling

The Laravel Rust scheduler runs a command that identifies requests still
awaiting a decision beyond the specified waiting period. The command rechecks
the state under the request consistency boundary and records a reminder intent
with a durable duplicate-suppression key. It does not directly send mail or
mutate the request lifecycle. The same notification worker processes reminder
delivery.

Repeated or overlapping scheduler invocations must not create duplicate reminder
intents for the same defined occurrence. A request that is no longer submitted
must not produce a new reminder. The detailed design shall define the waiting
period, recurrence and duplicate key, execution frequency, recovery after
downtime, and treatment of an intent already created when a request is decided.
It shall also define the scheduling of notification recovery and attachment
cleanup so that failures remain observable without blocking web requests.

### 11.3 Delivery and recovery flow

```text
Business transaction -> committed notification intent
  -> reserve dispatch -> database queue job
  -> worker claims intent -> mail transport
  -> record delivery result in PostgreSQL

Interrupted dispatch or expired claim
  -> scheduled recovery -> eligible intent
```

The intent is authoritative across process boundaries. Dispatch and a queue
acknowledgement are not evidence of completed delivery. The worker records a
claim before sending, then finalizes the result using that claim identity.
Recovery of interrupted work and bounded retry use the same durable state.

A successful external SMTP acceptance followed by an interrupted result write
can produce another delivery attempt. The reference retains this limitation
rather than claiming a distributed exactly-once operation. A completed intent
is not automatically replayed through generic failed-job handling.

### 11.4 Mail and reminder responsibilities

The mail responsibility renders the event snapshot through the framework's
mailable mechanism. Demo capture and deployment SMTP are different transports
under the same mail abstraction. They do not determine whether the request
transition succeeds or whether another attempt is due.

The scheduler selects eligible submitted requests for the reminder occurrence.
The request and recipient occurrence identity prevents duplicate reminder
creation. A decision cancels pending reminders. An in-flight attempt follows
the detailed design's recovery and cancellation rules. Exact recipient,
content, retry, claim, and schedule rules remain in the detailed design.

## 12. Logging, audit, and error boundaries

Application logs are structured operational records. Web requests, jobs, and
scheduled operations carry correlation information sufficient to diagnose their
related work. Logs distinguish successful operations, recoverable failures, and
unexpected failures. They exclude credentials, tokens, private payloads, and
attachment content.

Business audit records are persistent and distinct from logs. The audit
responsibility records creation, draft modification, submission, approval,
rejection, and attachment changes with the acting identity, time, request, and
relevant business change. Each required audit record is committed with its
database operation. Administrators inspect these records through read-only
pages. No normal application operation edits or deletes audit history.

Expected validation, authentication, authorization, resource, and conflict
failures map to the corresponding browser-facing outcome. Unexpected application
or infrastructure failures are logged and return a safe error response. A
post-commit notification failure is an operational delivery failure, not a
reversal of the business operation. A failed file operation is not reported as a
successful upload or download. Detailed design and the browser-facing contract
define the exact error and recovery behavior, including handling of a failed
response after a committed mutation.

### 12.1 Failure boundaries and continuation

An unsuccessful authentication, authorization, input, or state check ends the
affected business operation and returns the appropriate browser-facing outcome.
A transaction failure does not leave independent successful business, audit, or
intent records. A response failure after a possibly committed operation requires
the caller to inspect the current state rather than automatically replay the
mutation.

A file operation failure prevents publication of an incomplete attachment.
Committed removal remains effective even when physical deletion must be
recovered later. A failed delivery leaves the successful business transition
committed and retains the durable delivery state for retry or operator
inspection. A scheduler interruption is recovered from persisted eligibility and
delivery state. Operational logging describes these failures without becoming a
substitute for business history. The detailed design owns the precise error
precedence, response mapping, and recovery rules.

### 12.2 Audit scope and retention

| Business operation | Recorded change |
| --- | --- |
| Create request | Establish the draft and initial business data |
| Edit draft | Record the changed content and resulting revision |
| Add or remove attachment | Record the attachment change and resulting revision |
| Submit request | Record the transition from draft to submitted |
| Approve request | Record the terminal approval |
| Reject request | Record the terminal rejection and reason |

The actor, request, occurrence time, resulting revision, and applicable state
transition belong to the audit record. The detailed design defines the exact
operation identifiers and change payloads. Reading, searching, and downloading
are not successful business mutations. Mail delivery attempts and cleanup work
are operational events rather than additional business audit records.

Audit history remains append-only through ordinary application behavior. The
administrative view reads those records directly. Operational log rotation
does not determine the retention of business history. No ordinary application
operation deletes requests or audit records.

### 12.3 Authentication, authorization, and validation failures

The web and business boundaries classify these failures before reporting an
operation as successful. A denied request does not reveal the contents of an
unreadable resource. The browser receives the appropriate sign-in, denial,
validation, or conflict outcome. The detailed design defines their precedence.

### 12.4 Database and uncertain commit failures

A definite failure of a required business transaction rolls back the related
business, audit, and intent writes together. A response failure or an unknown
commit outcome requires inspection of the current record. The application does
not assert that an uncertain transaction succeeded or rolled back.

### 12.5 File failures

A failed upload cannot publish incomplete attachment metadata. Failed physical
deletion after committed removal leaves the object eligible for cleanup without
restoring its availability. A failed download does not return a successful
empty object. Recovery uses the file registry under the consistency boundary
in section 10.

### 12.6 Queue, mail, and scheduler failures

A failed dispatch or interrupted claim leaves a durable intent for recovery.
A delivery failure does not roll back a committed request or decision. A
scheduler interruption leaves work discoverable through persistent eligibility.
The worker and scheduled commands record their actual outcomes independently
of the web response.

### 12.7 Unexpected application failures

Unexpected failures are mapped to safe responses and correlated operational
logs. The browser does not receive internal exception details. The detailed
design defines the relevant response, error, and recovery behavior.

## 13. Configuration and runtime modes

Application configuration is resolved at startup through Laravel Rust's
supported configuration mechanisms. Web, worker, and scheduler processes use
consistent database, storage, queue, and security settings. Deployment-specific
secrets are supplied outside committed files. Required values are validated for
the selected mode and process role. Configuration changes do not require changes
to business code.

| Concern | Local demonstration | Non-demo deployment |
| --- | --- | --- |
| Identity | Explicitly provisioned sample accounts | Explicitly provisioned non-demo accounts |
| Database | Local PostgreSQL with persistent data | Configured PostgreSQL with persistent data |
| File storage | Private local persistent filesystem | Private persistent filesystem accessible to the required processes |
| Mail | Local capture with no external delivery | Explicit SMTP configuration |
| Queue | PostgreSQL-backed Laravel Rust queue | PostgreSQL-backed Laravel Rust queue |
| Scheduler | Local scheduled process | Scheduled process under deployment supervision |
| Ingress | Localhost only | HTTPS at ingress or application boundary for public access |

The non-demo mode is the normal configuration. Demo mode is an explicit
selection and binds publicly accessible demo endpoints only to loopback on the
host. Its mail configuration cannot send to a real external recipient. The local
mail capture shall be inspectable and distinct from the application's
operational log. The detailed design shall define the capture mechanism and
exact configuration keys and validation rules. A non-demo deployment does not
fall back to demo secrets, credentials, or mail capture when required settings
are absent.

## 14. Local demonstration and deployment topology

After the documented prerequisites and dependency installation, one documented
startup command provisions or starts the local PostgreSQL service, initializes
or migrates the database without resetting existing data, provisions demo
accounts, and starts the web, worker, and scheduler processes. The startup path
reports readiness only when the required services and application are usable.
The browser accesses the application over loopback. The demonstration exposes a
way to inspect captured deliveries and scheduled processing. Normal shutdown and
restart retain persisted records and files. Reset is a separate documented
operation.

The container deployment builds frontend assets and a Rust application from
committed lockfiles. A runtime image contains the application and assets, and
does not require a frontend development server. Web, worker, and scheduler use
explicit execution roles from the same image. Database migration and non-demo
account provisioning are explicit deployment operations. Database and file
persistence must outlive container replacement. Runtime secrets and SMTP
configuration are supplied externally. Public ingress provides HTTPS, and the
application must handle session security consistently with the actual ingress
configuration.

The deployment definition shall demonstrate the supported container composition
and persistent data requirements without provider-specific infrastructure. The
reference does not require horizontal scaling, cloud identity, managed object
storage, an external queue service, or a separate frontend deployment.
Operational procedures shall document startup, shutdown, migration, backup of
required persistent state, and diagnosis of queue, scheduler, file, and
application failures.

### 14.1 Startup, readiness, and operational responsibility

The initialization path establishes persistent storage, applies migrations, and
provisions the accounts appropriate to the selected mode before the long-lived
processes become usable. The web process serves the application and exposes its
documented readiness response. The worker and scheduler have independent process
and processing status. Web readiness alone does not establish background
delivery or scheduler progress, and external SMTP availability is not a
prerequisite for accepting a business mutation.

The local startup script and deployment definitions coordinate processes and
persistent volumes. They do not implement business operations. The runtime
configuration and operator commands in sections 10 and 11 of the detailed design
are authoritative for process startup, readiness, shutdown, and reset.

### 14.2 Local demonstration and runtime image

```text
Local startup command
  -> build or reuse application image
  -> start persistent PostgreSQL
  -> migrate and provision demo accounts
  -> check configuration and storage
  -> start web, worker, and scheduler
  -> inspect readiness and report local URL
```

The local demonstration binds the web endpoint to loopback and uses private
persistent volumes and local mail capture. Its normal stop and restart preserve
data. Explicit reset removes only the dedicated demo state. The runtime image
contains the compiled application and built assets, not a required frontend
development server.

Non-demo deployment uses the same image and application behavior, with explicit
account provisioning, external configuration and secrets, HTTPS ingress, and
SMTP delivery. Database and private file persistence are outside the image.
The documented backup and restoration procedure treats them as an operational
set and preserves the application key separately.

### 14.3 Health and readiness

| Operational concern | Responsible boundary |
| --- | --- |
| Web readiness | Web health route and its required database and storage checks |
| Queue processing | Worker process status and durable notification intent state |
| Scheduled work | Scheduler process status and command outcomes |
| SMTP delivery | Mail transport outcomes recorded through the durable intent |

The web readiness result does not establish that background processing has
succeeded. External mail delivery remains independent of the ability to commit
a valid business operation. Health and operational responses do not expose
credentials or private configuration. Section 11 of the detailed design defines
the readiness endpoint and operational commands.

## 15. Verification boundaries

| Verification area | Required evidence |
| --- | --- |
| Rust application and HTTP feature tests | Authentication, server-side authorization, input validation, business transitions, browser-facing contract and failure outcomes |
| PostgreSQL integration | Real migrations, transactional rollback, consistent audit and outbox writes, stale revisions, competing decisions and attachment changes |
| Attachment integration | Private storage access, valid and invalid uploads, unauthorized access, recovery of incomplete operations and removal failures |
| Queue and scheduler integration | Durable intent after commit, recovery of undispatched intent, duplicate suppression, retry and exhausted failure observation, reminder eligibility and state changes |
| Frontend | Inertia page rendering, navigation, form feedback, permission-sensitive controls, and conflict feedback |
| Local end-to-end acceptance | Full three-role workflow, attachment handling, audit inspection, local mail capture, scheduled processing, restart persistence and documented reset |
| Build and CI | Reproducible installation, Rust formatting and linting, compilation, TypeScript checks, tests, production asset and application builds, migration and container build validation |

Tests that verify relational transaction or concurrency behavior use PostgreSQL
rather than a substitute database. Mail delivery tests use local capture or
framework test mechanisms without live credentials. Tests of the durable
recovery path must exercise actual persistence and not rely only on a fake that
reports a successful dispatch. No production cloud account is required for
ordinary CI.

The selected framework release must be verified for the required Inertia
integration, PostgreSQL transaction and concurrency behavior, session
authentication, authorization, private storage, database queue, mail, scheduling
and test support before initial implementation. A missing required capability is
a design issue to resolve explicitly rather than a reason to silently omit a
requirement or assume a PHP API. The detailed design and implementation policy
shall establish the concrete verification procedures and supported versions
before implementation begins.

### 15.1 Test responsibilities

Unit tests isolate pure application rules where those rules can be exercised
without external I/O. HTTP feature tests exercise the server entry points,
middleware, authorization, and actual Inertia response mapping. PostgreSQL
integration tests exercise constraints, migrations, transaction rollback,
concurrency, and durable outbox state. File and delivery integration tests
exercise the specified private storage and mail boundaries, including recovery,
using local test resources rather than production services.

Frontend tests verify page and component behavior, forms, navigation, and
feedback. Contract tests verify agreement with the browser and data contracts in
the detailed design. The end-to-end acceptance exercise verifies the running
application and its three-role workflow, persistence, and background work.
Passing a mocked component test does not replace required integration or
acceptance evidence.

### 15.2 Continuous integration

The credential-free CI pipeline installs dependencies from the committed
lockfiles, checks formatting, static analysis, and types, runs the backend,
frontend, integration, and contract tests, and verifies production builds,
database migrations, and the container build. Test infrastructure provides
PostgreSQL and the required local substitutes for external effects. The
implementation policy owns the concrete contributor and CI commands. CI
validates the application but does not authorize production deployment.

### 15.3 Unit and application rule tests

Unit tests exercise application rules that do not require infrastructure. They
separate the fixed lifecycle and pure validation decisions from HTTP and
persistence. Tests of a pure rule do not establish that the server enforces it
under concurrent changes to persisted data.

### 15.4 HTTP feature and contract tests

HTTP feature tests exercise native middleware, authentication, authorization,
validation, page rendering, redirects, conflict responses, and attachment
access. Contract checks compare actual routes, page properties, and response
semantics with the detailed design. They include direct visits and failure
precedence rather than only successful navigation.

### 15.5 PostgreSQL integration tests

PostgreSQL tests verify migrations, relational constraints, transactions, row
locking, revisions, and rollback of required audit and intent writes. Competing
mutations exercise the actual database consistency boundary. A fake persistence
layer cannot establish those PostgreSQL guarantees.

### 15.6 File, queue, mail, and scheduler integration tests

File tests exercise private storage, publication, authorized download, removal,
and recovery. Queue tests exercise real database-backed dispatch and durable
claim behavior. Mail tests use the specified local capture or controlled local
SMTP endpoint. Scheduler tests cover eligibility, duplicate suppression, and
recovery of outstanding work. These tests distinguish business commit from
external delivery and cleanup outcomes.

### 15.7 Frontend tests

Frontend tests verify the role-sensitive page composition, forms, navigation,
feedback, and presentation of server-provided data. They verify rendering and
interaction without treating hidden controls as the security boundary. The
server and integration tests establish actual authorization and persistence.

### 15.8 Running application acceptance

The acceptance exercise uses the real local composition and all three roles.
It covers request creation and editing, attachment access, submission, both
terminal outcomes, captured notifications, scheduled reminders, and read-only
audit inspection. Restart persistence and the documented demo reset are part
of the exercise. The detailed design specifies the concrete observations. The
implementation policy owns the contributor commands and validation convention.

## 16. Detailed design and contract responsibilities

The detailed design shall specify the following decisions within the boundaries
of this document:

- The selected supported framework and toolchain versions, supported native
  APIs, and concrete application structure.
- The browser-facing contract, including routes, Inertia page identifiers and
  properties, form inputs, validation constraints, authorization outcomes,
  redirects, error status and attachment responses.
- Database schema, constraints, indexes, migration and account provisioning
  behavior, session settings, and the transaction and revision-check sequence.
- File size and type limits, private storage layout, safe download handling, and
  upload and deletion recovery.
- Notification intent and job identity, recipient selection, delivery claim,
  retries, failure and recovery behavior, reminder period and duplicate
  suppression, and scheduler frequency.
- Configuration and startup checks, process commands, local mail capture and
  inspection, local demonstration readiness and reset, and the deployment
  lifecycle.

The implementation policy shall define implementation and maintenance
conventions, dependency and version history rules, and validation practices.
Exact private helper structure and equivalent framework wiring that do not
change specified behavior may remain implementation details. The initial
implementation may begin only after the authoritative document set and required
contracts define all implementation-significant behavior.

## 17. Current limitations and extension boundaries

The current architecture is one Laravel Rust application with an Inertia, React
and TypeScript browser client, PostgreSQL, private filesystem storage,
database-backed queue processing, scheduled commands, and local or SMTP mail
delivery. Container deployment is provider-neutral.

A later cloud deployment, storage adapter, identity integration, or
independently deployed capability may be introduced when a specific requirement
justifies it. Such a change must preserve or deliberately revise the relevant
application contracts and security and consistency boundaries. The current
design does not introduce a BFF, parallel REST API, distributed transaction
coordinator, service registry, dynamic router, workflow engine, or
cloud-specific infrastructure to anticipate those extensions.

## 18. Framework and reference ownership

The reference distinguishes framework-owned mechanisms from the application
material that demonstrates their use.

| Framework and library responsibilities | Reference application responsibilities |
| --- | --- |
| Laravel Rust routing, middleware, Inertia, authentication, and request protection | Application routes, role policies, and request operations |
| Framework database, migration, cache, and session mechanisms | Business schema, lifecycle, consistency boundaries, and account provisioning |
| Framework queue, console, scheduler, storage, and mail mechanisms | Durable notification intent, recovery, reminder selection, and file lifecycle |
| React, TypeScript, and Inertia client mechanisms | Application pages, shared presentation, and form interaction |

The example uses native mechanisms where they satisfy the requirements. It does
not introduce a second framework or require a developer to adopt a generic
workflow engine. The example business features and local deployment composition
can be adapted to a different domain within the applicable licensing terms.
Shared components remain reusable according to their actual responsibilities.

The public reference uses invented domain data and reserved sample identities.
It remains understandable without private organizational information, internal
documents, or another repository. The policy defines the publication and
licensing obligations.

## 19. Architectural invariants

The following properties summarize the architecture defined in this document.
The requirements, detailed design, and policy retain their respective authority.

1. The reference is one Laravel Rust application with an Inertia, React, and
   TypeScript client.
2. The server owns routes, identity, permission decisions, and business state.
3. Web, worker, and scheduler roles use the same application codebase and
   persistent infrastructure.
4. The supported workflow has three roles and a fixed request lifecycle.
5. PostgreSQL is the authority for business records and relational consistency.
6. Mutations of an existing request use its revision and consistency boundary.
7. Required audit and notification intent writes commit with the corresponding
   business mutation.
8. External mail and file effects have explicit recovery boundaries outside
   database atomicity.
9. Private attachment access requires authorized metadata associated with the
   owning request.
10. Durable intent state governs delivery, recovery, and duplicate suppression.
11. Operational logs remain separate from persistent business audit history.
12. Demo and non-demo modes use the same business and authorization semantics
    with distinct provisioning and transport configuration.
13. The supported deployment is provider-neutral and uses the built application
    and persistent PostgreSQL and private filesystem storage.
14. The detailed design owns the concrete browser and application data
    contracts.
15. The reference has no independently deployed BFF, parallel REST contract,
    distributed workflow system, or provider-specific infrastructure.

A deliberate change to an invariant requires a consistent change to the
responsible specifications. It is not an incidental implementation refactor.
