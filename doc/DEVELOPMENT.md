# Development guide

How to prepare a development environment and validate changes. For first use
and the complete browser walkthrough, start with
[`GETTING_STARTED.md`](GETTING_STARTED.md). For architecture and contracts,
see [`BASIC_DESIGN.md`](BASIC_DESIGN.md) and
[`DETAILED_DESIGN.md`](DETAILED_DESIGN.md).

## 1. Prerequisites

| Tool | Selected baseline or requirement |
| --- | --- |
| Git | Clone and maintain the repository |
| Rust | 1.99.0 via rustup, edition 2024, with rustfmt and Clippy |
| Node.js | 24.23.0 |
| npm | 11.21.3 |
| PostgreSQL | 17.12 for the supplied test and Compose paths |
| Docker | Docker Engine with BuildKit and Compose v2 for the container paths |
| curl | Demo startup health check and deployment integration check |
| OpenSSL CLI | Disposable credentials for the deployment integration check |

Host Rust and Node.js are needed for direct development checks. They are not
needed to run the container demo. A reachable disposable PostgreSQL server
with permission to create test databases is required for Rust integration
tests. Docker is one way to supply that server. The SMTP tests start their own
local endpoints and generate certificates.

The repository uses the versions selected by the manifests, lockfiles, and
`rust-toolchain.toml`. Do not upgrade dependencies as part of installing the
repository or validating an unrelated change.

## 2. Install

From the repository root, with the selected Node.js and npm available:

```sh
rustup toolchain install
rustc --version
cargo --version
node --version
npm --version
npm ci
```

`npm ci` installs the dependency set in `package-lock.json`. Cargo commands in
the validation path use `--locked` to preserve the resolution in `Cargo.lock`.
The first installation and image build require access to package and image
registries. Subsequent builds may reuse their caches. The selected image tags
are shown below. The Dockerfile and Compose definitions also pin their digests.

| Image | Selected tag |
| --- | --- |
| Frontend build | `node:24.23.0-trixie-slim` |
| Rust build | `rust:1.99.0-slim-trixie` |
| Application runtime | `debian:trixie-slim` |
| Database | `postgres:17.12` |

The frontend build produces assets under `public/build/`. Cargo produces its
build output under `target/`. These outputs are not a replacement for the
committed source and lockfiles.

## 3. Repository structure

| Path | Development responsibility |
| --- | --- |
| `src/app.rs`, `src/main.rs` | Framework configuration and process startup |
| `src/config/` | Application configuration sections and validation |
| `src/routes/`, `src/http/` | Browser routes, handlers, middleware, and page properties |
| `src/models/`, `src/policies/` | Stored identity, domain types, and authorization |
| `src/services/` | Business transactions, private files, audit, notifications, and readiness |
| `src/jobs/`, `src/mail/`, `src/console/` | Native queue jobs, transport integration, scheduled tasks, and operator commands |
| `resources/js/pages/`, `resources/js/components/` | Inertia React pages and shared presentation |
| `resources/js/types.ts` | Browser-facing types corresponding to server page properties |
| `resources/views/`, `resources/css/` | Application and mail templates, styles |
| `database/migrations/` | Compiled Laravel Rust migrations |
| `database/deployment/` | SQL for deployment role preparation and runtime grants |
| `tests/` | Real-process, PostgreSQL, SMTP, and deployment integration checks |
| `resources/js/tests/` | Frontend behavior and formatting helper tests |

The application uses one Rust executable and one Inertia frontend, rather
than a separately deployed browser API or BFF. Changes to a browser contract
must remain consistent with the detailed design and the server and frontend
types. Business permissions are enforced on the server, not just by hiding
controls in React.

## 4. Local database for development tests

The Rust integration tests create individual databases, start application
processes, and use temporary private storage and capture directories. Set
`TEST_DATABASE_URL` to a dedicated PostgreSQL server and login that can create
and remove these test databases. Never point it at production or at a shared
business database.

For a disposable server on an unused local port, run:

```sh
docker run --detach --name reference-test-postgres \
  --publish 127.0.0.1:55432:5432 \
  --env POSTGRES_USER=reference \
  --env POSTGRES_HOST_AUTH_METHOD=trust \
  postgres:17.12@sha256:97fb53376be3e4fb1a8a61421daa69dcc3bf2fa39bda3259f5245f9a455af1a9
```

Wait until the server reports readiness:

```sh
docker exec reference-test-postgres pg_isready --username reference --dbname postgres
export TEST_DATABASE_URL=postgres://reference@127.0.0.1:55432/postgres
```

The trust-authenticated server is a disposable local test fixture, not a
secure deployment database. Keep it isolated, use it only for tests, and
remove only the container created for this purpose after validation:

```sh
docker rm --force reference-test-postgres
unset TEST_DATABASE_URL
```

A test database administrator is needed to create fixtures and inject
controlled failures. The separate deployment integration check establishes
that ordinary application operations work with restricted credentials.

## 5. Backend development

Use the framework's configuration, routing, authentication, database,
filesystem, queue, mail, scheduler, and console facilities. Preserve the
business transaction, authorization, revision, and outbox boundaries in the
detailed design.

For a complete runnable development instance, use `./scripts/demo.sh`. It
builds the frontend and backend from the current checkout and starts the
required process roles. Run it again after changing source to build and start
the updated application. The demo volumes survive a normal stop and restart.
A host-side Rust build does not replace the already running container image.

Inspect the process logs while exercising the application:

```sh
docker compose --project-name reference-demo --file compose.demo.yaml logs --tail=100 web worker scheduler
```

When inspecting a migration, use the dedicated test databases or the demo.
The deployment path separates migration credentials from ordinary runtime
credentials. Follow [`DEPLOYMENT.md`](DEPLOYMENT.md) for that path. Do not
run destructive refresh commands against a retained database.

## 6. Frontend development

The React pages under `resources/js/pages/` receive typed properties from
Laravel Rust through Inertia. Shared controls and navigation are under
`resources/js/components/`. The TypeScript contract is in
`resources/js/types.ts` and the corresponding server properties are in
`src/http/wire.rs`.

```sh
npm run types:check
npm run check
npm run test
npm run build
```

Use the production asset build before the Rust integration tests because the
web process serves those assets. The supported runnable application uses the
Laravel Rust web server. A frontend-only page server is not a substitute for
server sessions, form redirects, authorization, or database behavior.

Frontend tests cover formatting helpers, page rendering, navigation, form
feedback, pending state, and permission-sensitive controls. Use the real
browser walkthrough to verify the integrated workflow after relevant changes.
The authoritative HTTP and page-property contracts are in detailed design
section 4. There is no separate generated API client to maintain.

## 7. Validation commands

### 7.1 Host checks

With the toolchains installed and the disposable test database ready, run:

```sh
npm ci
npm run types:check
npm run check
npm run test
npm run build
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
```

The commands must succeed without disabling lint rules, ignoring required
cases, or changing the selected dependency versions. Remove the disposable
test server after use as described in section 4.

To run one integration group during development, select its test target:

```sh
cargo test --locked --test notifications
```

This narrower command does not replace the complete test suite when the
complete suite is required for validation.

| Integration target | Coverage |
| --- | --- |
| `identity` | Accounts, sessions, role access, and authentication |
| `sign_in` | Credential validation, rate limiting, and trusted ingress |
| `browser_contract` | Routes, Inertia responses, HTTP errors, and input precedence |
| `workflow` | Migrations, transactions, revisions, concurrency, audit, and notification intents |
| `attachments` | File validation, authorization, storage consistency, and cleanup |
| `notifications` | Database queue, mail transport, retry, claims, reminders, and restart recovery |
| `modes` | Configuration, readiness, operational commands, and runtime mode boundaries |

The backend tests start actual application subprocesses, send HTTP requests,
and exercise PostgreSQL constraints and transactions. The notification tests
use a controlled local SMTP endpoint with trusted and untrusted test
certificates. They exercise STARTTLS, implicit TLS, failure outcomes, and
recovery without production SMTP credentials.

### 7.2 Container and migration checks

```sh
docker build --tag laravel-rust-spa-reference:local .
docker compose --file compose.demo.yaml config --quiet
./tests/deployment-compose.sh
```

The deployment integration script generates disposable credentials, uses an
isolated Compose project, validates the deployment definition, and checks
actual migration and runtime login separation. It exercises ordinary
application operations, forbidden database operations, the independent
connection URL paths, missing URL rejection, and repeated migrations and
grants. Its SMTP failure exercise is local and does not contact a real mail
service. The script removes its own temporary resources when it finishes.

The `workflow` integration tests also verify migration application on empty
and current databases. A repeated migration must preserve data and report no
pending migrations.

### 7.3 End-to-end acceptance

Use the walkthrough and pass criteria in
[`GETTING_STARTED.md`](GETTING_STARTED.md#4-milestone-1-local-demo) when
validating the full integrated application. Exercise the three roles, private
attachments, decisions, notification contents, reminder uniqueness, and
restart persistence. Reset only the deliberately disposable local demo.
The detailed design specifies the mandatory automated and manual acceptance
observations.

## 8. Continuous integration

The workflow in [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs
on pushes to `master` and pull requests.

| Job | Checks |
| --- | --- |
| `frontend` | Locked npm installation, TypeScript checking, formatting and lint, frontend tests, production assets |
| `rust` | Frontend asset build, pinned Rust toolchain, rustfmt, Clippy, PostgreSQL-backed tests, locked release build |
| `container` | Image build, both Compose definitions, deployment role and runtime integration, demo startup, readiness, status, deliveries, and reset |

All jobs use disposable infrastructure and no production credentials. CI is a
verification pipeline, not an automatic deployment or release pipeline.
A successful job does not establish the behavior of an external production
SMTP service or ingress.

## 9. Working with the specifications

Read [`POLICY.md`](POLICY.md) before changing the repository. The requirements
own scope, the basic design owns architectural responsibilities, and the
detailed design owns concrete behavior and interfaces. Keep tests and
implementation aligned with those documents. Correct a genuine specification
or implementation defect at its responsible source rather than silently
changing a guide to describe the divergence.

Use the existing one-purpose, one-commit, one-pull-request workflow. Keep
local keys, database data, private files, test artifacts, and generated build
output out of version control.
