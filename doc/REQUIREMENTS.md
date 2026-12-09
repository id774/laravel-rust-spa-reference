# Requirements: a Laravel Rust SPA reference application

## 1. Purpose of this document

This document defines the purpose, supported scope, required behavior, and
limitations of `laravel-rust-spa-reference`. It defines what the reference
application must demonstrate rather than how each feature must be implemented.

The basic design, detailed design where required, implementation policy, and
browser-facing contracts shall define the system composition,
implementation-significant behavior, and development rules within their
respective responsibilities. They shall conform to this document.

Requirements described as current belong to the supported initial reference.
Future directions are not implementation requirements for the current reference.

## 2. Name and position

`laravel-rust-spa-reference` is a public reference implementation for developing
transactional business single-page applications with Laravel Rust, Inertia,
React, and TypeScript.

The repository demonstrates one coherent way to use these technologies together
with relational persistence, authentication, authorization, file handling,
background processing, auditing, testing, and deployment. It is a working
reference application rather than a new application framework or a collection of
unrelated examples.

The reference shall be understandable and usable on its own. A developer shall
not need another repository, a private standard, or an internal document to
understand its requirements or run the application.

## 3. Purpose

A transactional business web application needs more than HTTP routing and a user
interface. It must handle user identity, permissions, input validation,
persistent business state, concurrent updates, files, notifications, failures,
and operational concerns consistently.

The reference shall demonstrate how these concerns are integrated using the
native mechanisms of Laravel Rust and its Inertia integration. It shall make
normal framework conventions visible rather than hide them behind a second
framework.

The application shall provide a complete, reproducible example that developers
can study, run locally, adapt to another business domain, and deploy within the
supported environment.

## 4. Intended application class and boundaries

The reference is intended for interactive, authenticated business applications
in which users work with forms, lists, detail views, and persistent business
records. Representative examples include request and approval systems,
administrative applications, case management, and internal operational
applications.

The current reference is not:

- a universal architecture for every type of web application
- a replacement for Laravel Rust, Inertia, React, or TypeScript
- a PHP implementation of Laravel or a compatibility layer for PHP applications
- an independently deployed REST API backend for a separately routed browser
  client
- a microservice platform or a distributed workflow engine
- a general-purpose identity management, document management, or workflow
  product
- a native mobile application, static-site generator, or dedicated server-side
  rendering platform
- a performance benchmark or a claim of superiority over other frameworks.

## 5. Reference application domain

The sample domain is a generic request and approval application. Its data and
terminology shall be independent of any real organization or industry.

The application shall demonstrate three roles:

- **Requester**: creates, edits, and submits their own requests.
- **Approver**: reviews submitted requests and records approval or rejection
  decisions.
- **Administrator**: inspects all requests and their audit history.

The minimum lifecycle is:

```text
DRAFT -> SUBMITTED -> APPROVED
                   \-> REJECTED
```

A request starts in `DRAFT`. Submission moves it to `SUBMITTED`. Approval or
rejection moves a submitted request to its respective terminal state. The
current sample does not reopen terminal requests, implement arbitrary workflow
definitions, or require multi-stage approvals.

The roles and fixed lifecycle exist to demonstrate common business application
responsibilities. They are not a general model of all approval processes.

## 6. Development model

### 6.1 Specification-driven development

The repository shall maintain separate authoritative descriptions of
requirements, basic design, implementation and maintenance policy, detailed
design where necessary, and externally observable browser-facing behavior.

The browser-facing contract shall specify the application routes, accepted
inputs, page data, response and error behavior, and authentication and
authorization requirements. The contract shall respect the Inertia protocol. The
current reference does not require a parallel JSON REST API or an OpenAPI
contract for such an API.

Implementation shall conform to the authoritative documents. A change to
specified behavior shall update the affected specification together with the
implementation. Implementation instructions shall not substitute for missing
specifications.

### 6.2 Framework mechanisms and reusable components

Use Laravel Rust's supported mechanisms for application responsibilities such as
routing, request validation, persistence, sessions, authorization, storage,
queues, mail, scheduled commands, and testing where they meet the requirements.
Do not assume that an API from Laravel PHP exists in Laravel Rust.

The frontend shall demonstrate reusable layout, navigation, form controls,
lists, validation feedback, loading and error states, and authorization-aware
presentation. The backend shall demonstrate coherent reuse of common application
behavior and business capabilities.

A custom abstraction shall exist only when it serves a concrete application
responsibility. Reuse shall not require adopting applications to copy unrelated
sample-domain behavior or hide the normal framework interfaces.

## 7. Frontend and browser interaction

The frontend shall be a React and TypeScript single-page application integrated
with Laravel Rust through Inertia. The server owns application routes and
supplies page data. The browser presents the pages, handles user interaction,
and performs navigation through the Inertia integration without a full document
reload for ordinary internal navigation after the initial page load.

The frontend shall provide the sign-in screen, request list, request creation
and editing forms, request detail view, approval queue, decision controls,
attachment access, and administrative audit views. Lists shall support
pagination and filtering by relevant request state. Request lists shall support
a search by title.

The application shall support ordinary browser navigation, direct access to an
authorized page, and recovery from validation failures without losing valid form
input unnecessarily. The UI shall clearly communicate the outcome of a
submission or decision and present actionable validation or error feedback.

The browser shall not connect directly to a database or privileged
infrastructure. Server-side authorization shall determine which records and
operations are available. The visibility of a frontend control is not an
authorization boundary.

A separate client-side routing architecture, an independently deployed BFF, and
a public API for third-party clients are not required in the current reference.

## 8. Backend and application boundary

The backend shall be implemented in Rust using Laravel Rust. The same web
application shall serve the Inertia pages and execute the business operations.
Logical responsibilities for identity, requests, approvals, attachments, audit,
notifications, and configuration shall remain identifiable within one
application.

The current reference shall use a single application codebase and one business
consistency boundary. Web requests, queue processing, and scheduled tasks may
execute in separate processes using the same application. They shall not be
treated as independently owned business services.

The application shall use documented Laravel Rust features and supported Rust
libraries. Required capabilities shall be verified against the actual framework
version selected for implementation. The reference shall pin its dependencies
and record the supported toolchain and framework versions. A beta release shall
not be represented as a guarantee of API stability or production maturity.

The reference shall not require PHP, Composer, or a separately implemented
Node.js business backend at runtime. Node.js may be used for frontend
development and asset building.

## 9. Authentication and authorization

### 9.1 Authentication

The application shall provide sign-in and sign-out using Laravel Rust's
supported session-based authentication mechanism. User accounts and their roles
shall be persisted, and passwords shall be stored using a supported password
hashing mechanism rather than in plaintext. Authentication state shall not be
entrusted to client-provided role claims.

Requests that require an authenticated session shall reject or redirect
unauthenticated access according to the browser-facing contract. Sign-out shall
invalidate the authenticated session. State-changing browser requests shall be
protected against cross-site request forgery using the framework's supported
mechanisms.

The local demonstration shall provide fixed, documented sample accounts for the
three roles and use the same authentication and authorization behavior as the
deployed application. The demonstration accounts shall be restricted to the
local demonstration configuration. A non-demo deployment shall not provision or
accept fixed demo credentials and shall require explicitly provisioned accounts.

Public account registration, password reset through a live external mail
service, single sign-on, and integration with a third-party identity provider
are not required for the current sample.

### 9.2 Authorization

Authorization shall be enforced on the server for every protected operation,
including access through direct URLs or manually constructed requests. Identity,
role, ownership, and business state shall be considered where relevant.

- A Requester may list and read their own requests, create a draft, edit their
  own draft, manage attachments on their own draft, and submit their own valid
  draft. They may read the subsequent state of their own submitted or decided
  requests.
- An Approver may list the approval queue, read requests that have been
  submitted or decided, read their attachments, and approve or reject requests
  that are awaiting a decision. An Approver shall not decide their own request.
- An Administrator may read all requests, attachments, and business audit
  records. The administrative role does not grant a separate permission to edit,
  submit, approve, or reject a request.

The sample shall use distinct accounts for the three roles. Requests and
attachments shall not be accessible to an unauthorized Requester merely because
the resource identifier is known. The current sample is not required to provide
a user-management interface or configurable role editor.

## 10. Reference business requirements

### 10.1 Draft creation and editing

A Requester shall be able to create a request with a title and description. The
application shall assign an identity, owner, initial state, and creation and
update times. Required fields and input constraints shall be checked by the
server. Invalid input shall not create or modify valid persisted business state.

A Requester shall be able to edit the title and description of their own draft.
Once a request has been submitted, the request content and attachments shall no
longer be editable through the current workflow.

Deletion of a request, delegation, reassignment, and resubmission of a rejected
request are outside the current workflow.

### 10.2 Submission

A Requester shall be able to submit their own valid draft. Submission shall
transition the request from `DRAFT` to `SUBMITTED` and make it available for
approval. The state change, its required audit record, and the durable
notification intent shall be committed consistently.

An invalid or unauthorized submission shall not change the request or create a
successful transition record or corresponding notification intent.

### 10.3 Approval and rejection

An authorized Approver shall be able to approve or reject a request in
`SUBMITTED` state. A rejection shall include a non-empty reason. The resulting
state, acting identity, decision time, and rejection reason where applicable
shall remain available to authorized users.

A valid decision shall create the corresponding audit record and durable
notification intent in the same consistency boundary as the state change. A
conflicting or invalid decision shall be rejected rather than silently replacing
a prior decision or repeating a transition.

### 10.4 Administration

The Administrator shall be able to inspect all requests and their business audit
history. The reference shall expose the information needed to understand who
performed each recorded operation, when it occurred, and what business change it
represents.

Administrative access shall not silently bypass workflow constraints or change
existing audit records.

## 11. Persistence, concurrency, and transactions

PostgreSQL shall be the supported relational database for the local
demonstration, ordinary integration tests, and deployed application. The
reference shall provide migrations and reproducible database initialization.
Business data shall persist across ordinary application restarts.

Database changes that form a single business operation shall succeed or fail
together. The request state transition, its required audit record, and its
durable notification intent shall not become independently committed partial
results.

Concurrent changes shall not silently overwrite each other. In particular, two
simultaneous decisions on the same submitted request shall not both succeed or
produce two successful decision records. A conflicting update shall be
communicated to the affected user, who shall be able to reload the current
state.

The database transaction does not extend to file storage, email delivery, or
other external services. The application shall handle failures across these
boundaries without exposing an inconsistent business result as success. Detailed
recovery rules and concurrency mechanisms belong to the design specifications.

The reference shall not require a distributed transaction coordinator or a
second database engine in the current scope.

## 12. Attachment requirements

A Requester shall be able to upload, list, download, and remove files attached
to their own draft. Authorized users shall be able to list and download existing
attachments after submission according to their access to the request.

The file body shall reside in application-managed file storage. The relational
database shall retain the metadata needed to associate a file with a request,
identify its original display name, and enforce authorized access.

The application shall use Laravel Rust's supported storage mechanisms. The
current baseline shall support persistent filesystem storage. The application
shall not require a cloud object-storage account to run the sample.

File size and accepted file types shall have documented limits enforced by the
server. An uploaded filename shall not control the actual storage path.
Downloads shall not bypass authorization through an unrestricted public file
URL. An incomplete or failed upload shall not appear as an available attachment.
Storage and metadata failure handling shall be defined in the design.

The sample shall contain no real private documents or production data.

## 13. Notifications, background processing, and scheduling

### 13.1 Asynchronous notification delivery

Submission shall request a notification for the approval role. Approval and
rejection shall request a notification for the Requester. The sample shall
demonstrate email as the notification channel and use Laravel Rust's queue and
mail mechanisms for background delivery.

The intent to deliver a required notification shall be durable once the business
transaction commits. A worker shall process that intent after commit. A failed
email delivery shall not roll back an already successful submission or decision.

Recoverable delivery failures shall be retried under a documented retry policy.
Exhausted failures shall remain observable to an operator. The design shall
define recovery and duplicate-handling behavior. The requirement is not an
exactly-once guarantee from an external mail service.

The local demonstration shall capture notification deliveries in an inspectable
local form without sending messages to real recipients. A non-demo deployment
shall support delivery through an explicitly configured SMTP service.
Notification processing shall be testable without live mail credentials.

### 13.2 Scheduled work

The sample shall demonstrate Laravel Rust's scheduling facilities through
reminders for requests that remain in `SUBMITTED` state beyond a documented
waiting period. The scheduled operation shall identify eligible requests and
request background notification delivery to the approval role. A request that is
no longer awaiting a decision shall not generate a new reminder.

Reminder timing, duplicate suppression, execution frequency, and failure
recovery shall be specified in the design. Operators shall be able to verify
scheduled processing and notification outcomes in the local demonstration.

No general-purpose workflow engine, event broker, external notification
platform, or real-time broadcasting service is required for the current sample.

## 14. Logging and auditing

Application logging and business auditing shall remain separate
responsibilities.

Application logs shall use structured records suitable for diagnosis, support
correlation of related operations, and distinguish informational, recoverable,
and failed operations. Unexpected failures shall be diagnosable without exposing
private application payloads or credentials.

The business audit history shall persist records for draft creation and
modification, submission, approval, rejection, and attachment changes. Records
shall identify the relevant request, operation, acting identity, time, and
business state change where applicable. The audit model shall not expose
passwords, session tokens, or file contents.

Required audit records for database changes shall be committed consistently with
the corresponding business changes. The application shall not offer a normal
operation to modify or delete existing audit records. The administrative
interface shall provide read-only access to the sample's audit history.

## 15. Input validation and error handling

All external inputs shall be validated before they become application state.
Frontend validation may improve usability but shall not replace server-side
enforcement.

The application shall distinguish invalid input, missing authentication,
insufficient permission, missing resources, state conflicts, storage failures,
and unexpected server failures. It shall expose consistent, documented outcomes
appropriate to Inertia navigation, form submissions, and attachment responses.

An expected failure shall not be reported as a successful business operation. An
unexpected failure shall provide an appropriate user-facing response and enough
server-side diagnostic information for an operator. Error responses and logs
shall not expose secrets, private stack traces to users, or unnecessary
infrastructure details.

## 16. Configuration and operational requirements

Deployment-specific configuration shall be externalized from business logic and
loaded through documented application configuration. Database settings,
application secrets, storage locations, mail settings, and queue and scheduler
settings shall be configurable without source changes.

The application shall distinguish demonstration configuration from non-demo
deployment configuration. The demo shall be explicitly selected and restricted
to local access. A non-demo deployment shall not fall back to demo identities or
insecure demo settings when required configuration is missing.

The repository shall document supported prerequisites, startup, database
initialization and migrations, configuration, normal shutdown, persistent data,
background workers, scheduling, and diagnosis of failed operations. Missing
required configuration shall be detectable rather than silently resulting in a
misleadingly successful startup.

## 17. Local demonstration and deployment

### 17.1 Local demonstration

The first runnable path for a newly cloned repository shall be a fully local
demonstration. After the documented prerequisites and dependencies have been
installed, a developer shall be able to start the application and its required
local services with one documented command and use the sample from a browser.

The demonstration shall require no cloud account, external identity provider,
external mail service, API key, or manual editing of an environment file. A
local container runtime for PostgreSQL and other local processes is permitted.

The demonstration shall support the full workflow: sign in as Requester, create
and edit a draft, attach a file, submit it, sign in as Approver, record a
decision, and sign in as Administrator to inspect the audit history. Local
notification deliveries and scheduled processing shall be inspectable. Ordinary
restart shall preserve business data, and the documentation shall identify the
separate operation for resetting demo data.

The local path shall reuse the application logic, database model, authentication
and authorization, and browser-facing contracts used by the deployed
application. Differences shall be confined to explicit configuration,
demonstration accounts, local service provisioning, and infrastructure adapters.
The demonstration shall not be represented as a secure public deployment.

### 17.2 Deployment baseline

The current supported deployment baseline shall be a containerized Laravel Rust
application with PostgreSQL, persistent file storage, queue processing, and
scheduled work. Frontend assets shall be built and served as part of the
application deployment. The repository shall provide a reproducible container
build and documented deployment and configuration procedures.

The deployment shall support explicit non-demo account provisioning, externally
supplied secrets, persistent data, and configured SMTP delivery. Public network
deployment shall require HTTPS at the application or its ingress boundary.
Application startup, database migration, and background process operation shall
have documented procedures.

The current baseline shall not require a particular cloud provider. AWS and
other managed infrastructure deployments are possible future extensions rather
than supported current deployment targets. No provider-specific identity
service, object store, infrastructure-as-code stack, or external queue service
is required for the initial reference.

## 18. Testing and continuous integration

The repository shall provide repeatable automated checks using the selected Rust
and frontend toolchains. Ordinary CI shall require no production credentials or
external cloud accounts. A required check shall fail CI when its guarantee is
not satisfied.

The initial implementation shall include checks for:

- dependency installation from committed lockfiles, formatting, linting, Rust
  compilation, and TypeScript type checking
- backend unit and integration tests using the supported relational database
  where persistence semantics are relevant
- frontend tests for representative navigation, forms, validation feedback, and
  authorization-aware presentation
- authentication, role enforcement, ownership enforcement, and unauthorized
  direct access
- valid and invalid state transitions, transactional consistency, concurrent
  decisions, and rejected invalid input
- attachment authorization, upload validation, and failure handling
- durable notification intent, background delivery, retry behavior, and
  scheduled reminders without live external credentials
- browser-facing route and page-data contract conformance
- production asset and backend builds, database migration verification, and
  container build validation.

The complete local workflow shall be verified through an end-to-end acceptance
exercise. Tests shall use invented data. Documentation shall identify the
commands, prerequisites, and expected results for validation and the
demonstration.

The current CI requirement does not imply automatic production deployment or the
use of real external accounts during tests.

## 19. Security and privacy

The repository is public. Source code, configuration, examples, fixtures,
documentation, commit messages, and pull requests shall not contain live
credentials, confidential hostnames or network addresses, private organizational
or customer data, or internal infrastructure information.

Server-side access control, session security, cross-site request forgery
protection, input validation, secure file handling, and protection of
authentication secrets shall be included in the application design. The non-demo
deployment shall use secure configuration and least privilege for database and
storage access. The local demonstration shall not transmit notifications to real
recipients or expose demo accounts through the non-demo deployment.

The reference shall document known limitations of the selected framework and
supported deployment. It does not claim independent security certification or
suitability for every production environment.

## 20. Maintainability and compatibility

The reference shall favor normal Laravel Rust, Inertia, React, TypeScript, and
PostgreSQL conventions. Dependencies shall serve a required capability and
remain identifiable. The application shall avoid introducing additional
infrastructure or replacing framework mechanisms without a concrete requirement.

The basic design shall define the supported runtime composition and the detailed
design shall define behavior that would otherwise be ambiguous, including
transaction and retry rules, state transitions, browser-facing contracts, and
file handling. The implementation policy shall define development and validation
practices. Version history shall record releases rather than intermediate
development tasks.

The initial reference shall document the versions it actually supports.
Compatibility with Laravel PHP, all Laravel Rust beta versions, additional
database engines, or alternate frontend frameworks is not implied by this
specification.

## 21. Future directions and current limitations

Future extensions may include managed cloud deployments, object storage,
external identity providers, alternate notification transports, or extraction of
a business capability into an independent service when a concrete requirement
justifies the change.

None of these extensions is part of the current implementation scope. The
initial reference shall not pre-install a microservice platform, distributed
transaction mechanism, dynamic routing system, or independent orchestration
service. It shall not introduce a second client-facing API solely to anticipate
an unspecified future client.

The current reference is limited to the web SPA, the selected Laravel Rust and
React stack, the fixed request and approval workflow, PostgreSQL, the local
demonstration, and the documented container deployment baseline. It demonstrates
a complete application within those boundaries rather than claiming universal
coverage.
