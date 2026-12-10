# Getting started

Start here to run the reference application, exercise the complete local
workflow, and verify the repository. The local demo is the shortest path to
using the application. It requires no external account or mail service.

For the screens and roles, see [`USER_GUIDE.md`](USER_GUIDE.md). For contributor
commands, see [`DEVELOPMENT.md`](DEVELOPMENT.md). Deployment and operations are
covered in [`DEPLOYMENT.md`](DEPLOYMENT.md) and [`OPERATIONS.md`](OPERATIONS.md).

## 1. Three milestones

| Milestone | What it establishes |
| --- | --- |
| Local demo | The actual browser workflow, persistence, notifications, scheduled work, and local recovery can be exercised. |
| Repository validation | The dependency, test, build, migration, and container checks succeed. |
| Deployment | A configured HTTPS ingress, dedicated database, restricted application role, private storage, and SMTP service support the deployed application. |

The local demo and repository validation require no production credentials.
A real deployment needs operator-supplied infrastructure and credentials.
Completing the first two milestones does not establish production readiness of
an external environment.

## 2. Clone and prerequisites

Install Git, Docker Engine with BuildKit, Docker Compose v2, and curl. Docker
must be usable by the account running the commands. Install Docker separately
using the instructions for your operating system. No npm or Cargo command
installs Docker.

Verify the installation:

```sh
docker --version
docker compose version
docker info
curl --version
```

If a Docker command fails, correct the installation or daemon access before
running the demo. The initial build downloads the pinned base images and the
packages recorded in the lockfiles. Allow enough disk space for the image,
build cache, and persistent volumes. Port 8000 on loopback must be available.

```sh
git clone https://github.com/id774/laravel-rust-spa-reference.git
cd laravel-rust-spa-reference
```

Run the commands in this guide from the repository root. Use the default demo
project name, `reference-demo`, and do not override it with the name of a
separate deployment or another person's demo. The supported demo path uses
`compose.demo.yaml`, rather than the deployment definition.

## 3. Install

The demo builds the frontend and the Rust executable in containers. There is
no separate host dependency installation for milestone 1. The container build
uses the committed lockfiles and pinned toolchains.

For milestone 2, install the host development toolchains and frontend
packages as described in [`DEVELOPMENT.md`](DEVELOPMENT.md#1-prerequisites).
Use the same repository checkout for the demo and the validation commands.

## 4. Milestone 1: Local demo

### 4.1 Run it

```sh
./scripts/demo.sh
```

The command builds the application image, prepares local volumes and generated
secrets, starts PostgreSQL, applies migrations, provisions or verifies the
fixed accounts, checks readiness, and starts the web, worker, and scheduler.
It reports the URL and sample identities after the web health check succeeds
and all three application roles are running.

Open <http://127.0.0.1:8000/> and use the following credentials:

| Role | Email |
| --- | --- |
| Requester | `requester@example.test` |
| Approver | `approver@example.test` |
| Administrator | `administrator@example.test` |

The password for all three accounts is `ReferenceDemo123!`. It is deliberately
public and must not be reused as a deployment password.

Check the running services and notification states:

```sh
./scripts/demo.sh status
curl --fail http://127.0.0.1:8000/up
```

The web health endpoint returns `{"status":"ok"}` when ready. The worker and
scheduler must also be running to process notifications and reminders.

### 4.2 What the local mode is

The demo runs real PostgreSQL, database-backed sessions, a database cache and
queue, the application business logic, and private filesystem storage. It
uses the same workflow and authorization rules as deployment. The demo uses
HTTP on loopback, fixed sample accounts, a generated persistent application
key, and local mail capture. It does not send email over the network.

The application listens on host address 127.0.0.1 only. PostgreSQL is not
published to the host. The demo is for local learning and evaluation. It is
not a public deployment profile.

### 4.3 Walk through it

Use invented sample data and a harmless PDF, PNG, or JPEG file of at most
10 MiB. For details of each screen, see [`USER_GUIDE.md`](USER_GUIDE.md).

1. Sign in as the Requester. Select **New request**, fill in a title and
   description, and select **Create draft**. Note the request ID from the
   detail URL.
2. Edit the draft and save it. Upload the sample file, download it from the
   attachment list, and check that its contents match the original. Submit
   the request using **Submit for approval**.
3. Create a second request and submit it. Create a third request and leave it
   in `DRAFT` for the permission check.
4. Sign out and sign in as the Approver. Open **Approval queue**. The first
   two requests should be present. The third draft must not be readable,
   including by direct navigation to its detail URL.
5. Inspect the first request and approve it. Inspect the second and reject it
   with a reason. Sign out.
6. Sign in as the Requester and inspect the first and second requests. Confirm
   `APPROVED` and `REJECTED` respectively, including the rejection reason.
   Submit the third request and leave it awaiting a decision.
7. Use `./scripts/demo.sh deliveries` to inspect captured submission and
   decision email. Use the intent ID shown in the output to inspect a full
   message as described below.
8. Leave the third request submitted until a reminder appears. The demo
   waiting period is 60 seconds and the scheduler scans once per minute.
   Delivery is asynchronous. Allow the scheduler and worker to process it.
   Confirm that further scans do not produce another first reminder for the
   same request and recipient.
9. Sign out as the Requester and sign in as the Approver. Decide the third
   request and inspect its final state. Sign out and sign in as the Administrator.
10. Open **Requests** and **Audit log**. Confirm the requests, their decisions,
    their revisions, and the recorded audit history. The Administrator is
    read-only for workflow and attachment changes.

To inspect captured email:

```sh
./scripts/demo.sh deliveries
```

The output identifies the intent, capture time, recipient, subject, and
message ID. For example, if an actual listed intent has ID 1, use:

```sh
./scripts/demo.sh deliveries --intent 1
```

Verify the submission and reminder messages are addressed to the relevant
Approver, and that the decision messages are addressed to the Requester.
Inspect the request ID, title, state, event time, detail link, and rejection
reason where applicable. The messages include plain-text and HTML bodies.
Opening the detail link requires the normal application authorization.

### 4.4 Stop, restart, reset, and where the data lives

```sh
./scripts/demo.sh stop
./scripts/demo.sh
```

Stop removes the running demo containers without removing the volumes. After
restart, sign in again if needed and verify that the same request IDs, states,
revisions, audit history, captured messages, and downloaded attachment bytes
are present. The generated application key and database password persist.

The four dedicated volumes are `demo-database`, `demo-files`, `demo-capture`,
and `demo-secrets`, with the demo Compose project prefix. They hold PostgreSQL
data, private attachments, captured email, and generated secrets respectively.
Keep these volumes together when retaining a demo.

To deliberately discard all data from your own local demo:

```sh
./scripts/demo.sh reset
```

This removes all four demo volumes, including the generated secrets. It is
not a normal shutdown command. Start again with `./scripts/demo.sh` to create
an empty demo with fresh generated secrets and the same sample identities.
The default demo project is separate from the deployment project. Never use
reset as a deployment migration or recovery procedure.

### 4.5 Milestone 1 pass criteria

| Area | Observation |
| --- | --- |
| Startup | All three application roles run and `/up` returns HTTP 200. |
| Requester | Draft creation, editing, attachment upload and download, and submission succeed. |
| Approver | A draft is inaccessible. Approval and rejection succeed only for eligible requests. |
| Administrator | The request list and audit log are readable, with no workflow mutation controls. |
| Notifications | Submission, approval, rejection, and the first reminder are captured with the expected content. |
| Scheduler | Repeated scans do not create duplicate first reminders. |
| Persistence | Stop and restart preserve business state, audit history, attachment bytes, and captured messages. |
| Reset | Only the dedicated demo volumes are removed and the next start has no requests or captured messages. |

The detailed engineering acceptance conditions, including negative HTTP and
concurrency tests, are in [`DETAILED_DESIGN.md`](DETAILED_DESIGN.md), section 12.
The manual walkthrough is not a substitute for repository validation.

### 4.6 First-run troubleshooting

If image or package retrieval fails, check registry connectivity and retry
startup. Use the committed definitions rather than changing dependency
versions to make a local build succeed.

If port 8000 is occupied, identify the process or another demo using it. Stop
only an instance you intend to stop. Inspect container state and logs:

```sh
docker compose --project-name reference-demo --file compose.demo.yaml ps
docker compose --project-name reference-demo --file compose.demo.yaml logs --tail=100 web worker scheduler postgres
```

A readiness failure can result from database access, unapplied migrations,
account invariants, configuration, or private storage access. Preserve the
existing volumes while investigating. If the fixed accounts fail validation,
read the diagnostic before deciding whether the local data can be discarded.

If a request succeeds but email has not appeared, inspect the notification
state with `./scripts/demo.sh status`. Check the scheduler and worker logs.
The web health endpoint alone does not establish delivery progress. See
[`OPERATIONS.md`](OPERATIONS.md) for recovery and failure categories.

## 5. Milestone 2: Repository validation

Follow [`DEVELOPMENT.md`](DEVELOPMENT.md) for pinned toolchains, frontend
installation, the disposable PostgreSQL test database, Rust integration tests,
container builds, and deployment Compose verification. Keep the database used
for integration tests separate from the demo and deployment databases.

Run the required checks listed in the development guide. Confirm all commands
succeed, all mandatory tests run without ignored or filtered cases, and the
container deployment check verifies actual restricted database access. The
complete validation includes real database queue and local SMTP tests, rather
than just compilation or frontend rendering.

## 6. Milestone 3: Deployment

To deploy the application outside the local demo, follow
[`DEPLOYMENT.md`](DEPLOYMENT.md). Prepare a dedicated database, generated
application key, migration and runtime database credentials, private storage,
SMTP service, and an operator-managed HTTPS ingress. The deployment procedure
creates separate non-demo accounts and never provisions the demo identities.

Verify readiness through the configured HTTPS origin, sign in using the
provisioned accounts, and exercise a representative workflow and its delivery
path using authorized test recipients. Inspect the audit history, database
role separation, and persistence. A successful SMTP acceptance response does
not guarantee delivery to a recipient's mailbox.

## 7. Where to go next

| Goal | Document |
| --- | --- |
| Use the application by role | [`USER_GUIDE.md`](USER_GUIDE.md) |
| Develop and validate changes | [`DEVELOPMENT.md`](DEVELOPMENT.md) |
| Understand settings and mode boundaries | [`CONFIGURATION.md`](CONFIGURATION.md) |
| Configure a deployment | [`DEPLOYMENT.md`](DEPLOYMENT.md) |
| Inspect runtime state and recover from failures | [`OPERATIONS.md`](OPERATIONS.md) |
| Understand the design and contracts | [`BASIC_DESIGN.md`](BASIC_DESIGN.md) and [`DETAILED_DESIGN.md`](DETAILED_DESIGN.md) |
