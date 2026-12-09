# laravel-rust-spa-reference

A public reference implementation of a transactional business single-page
application using Laravel Rust, Inertia, React, TypeScript, and PostgreSQL.

It demonstrates one supported way to compose these technologies with session
authentication, role-based authorization, transactions, private attachments,
auditing, asynchronous email, scheduled work, configuration, continuous
integration, and container deployment. The sample domain is a generic request
and approval application.

## Current capabilities

- **Requester**: create, edit, and submit requests, and manage attachments on
  drafts they own.
- **Approver**: review submitted requests in the approval queue, and approve
  or reject them.
- **Administrator**: read all requests and inspect the audit history.
- Database-backed authentication, encrypted sessions, and server-side
  authorization in both runtime modes.
- PostgreSQL persistence with optimistic concurrency, local transactions,
  immutable audit records, and durable notification intents.
- Private attachment storage with recoverable upload and removal operations.
- Asynchronous email delivery through the framework's database queue and
  scheduled recovery and reminder creation.
- A fully local demo with fixed sample accounts and captured email, plus a
  provider-neutral deployment composition with verified SMTP over TLS.
- Reproducible dependency installation, container builds, and credential-free
  continuous integration.

The application is a single deployable application with separate web, worker,
and scheduler processes. It is a reference implementation for this application
class, rather than a general-purpose business framework. The deployment does
not depend on a particular cloud provider.

## Architecture

```text
Browser (React + Inertia)
   |
   | HTTP on demo loopback / HTTPS through deployment ingress
   v
Web (Laravel Rust)
   |-- PostgreSQL: accounts, requests, audit, sessions, cache, queue, outbox
   '-- Private filesystem: attachment objects

Scheduler ----> PostgreSQL: reminders, recovery, queue dispatch
Worker -------> PostgreSQL: queue, durable notification intents
   '-- Email: local capture (demo) or verified SMTP over TLS (deployment)
```

The web, worker, and scheduler use the same built application image. Inertia
connects browser pages to server-rendered page properties and form operations.
The server owns authentication, authorization, business rules, transactions,
and delivery state. Business operations commit before external email delivery.
See [`doc/BASIC_DESIGN.md`](doc/BASIC_DESIGN.md) and
[`doc/DETAILED_DESIGN.md`](doc/DETAILED_DESIGN.md).

## Technology stack

| Component | Version |
| --- | --- |
| Rust | 1.99.0, edition 2024 |
| Laravel Rust | 0.3.0, with the `database-postgres` feature |
| Lettre | 0.11.24, with Tokio and Rustls |
| React and React DOM | 19.3.1 |
| Inertia React and Inertia Vite | 3.8.0 |
| TypeScript | 5.9.3 |
| Tailwind CSS and its Vite plugin | 4.3.5 |
| Vite Plus and Vitest | 1.8.0 and 5.1.1 |
| Node.js and npm | 24.23.0 and 11.21.3 |
| PostgreSQL | 17.12 |

`Cargo.lock` and `package-lock.json` record the resolved dependencies.
`rust-toolchain.toml` selects the Rust toolchain. The container definitions and
CI pin the images by digest. For development prerequisites and exact commands,
see [`doc/DEVELOPMENT.md`](doc/DEVELOPMENT.md).

## Quick start

The first runnable path is a fully local demo. It needs Git, Docker Engine,
Docker Compose v2, and curl on the host. The first clone and build need network
access. The demo requires no cloud account, external mail service, `.env` file,
or host installation of Rust or Node.js.

Verify Docker before starting:

```sh
docker --version
docker compose version
docker info
```

Clone the repository and start the application:

```sh
git clone https://github.com/id774/laravel-rust-spa-reference.git
cd laravel-rust-spa-reference
./scripts/demo.sh
```

Open <http://127.0.0.1:8000/> after startup succeeds.

| Role | Email |
| --- | --- |
| Requester | `requester@example.test` |
| Approver | `approver@example.test` |
| Administrator | `administrator@example.test` |

The password for these local demo accounts is `ReferenceDemo123!`. These are
public sample credentials for the demo only.

Create a draft as the Requester, attach a file, submit the request, approve it
as the Approver, and inspect the audit log as the Administrator. Follow
[`doc/GETTING_STARTED.md`](doc/GETTING_STARTED.md#4-milestone-1-local-demo) for
the complete acceptance walkthrough, including rejection, reminders, and
persistence across restart.

| Command | Effect |
| --- | --- |
| `./scripts/demo.sh status` | Inspect containers and notification states. |
| `./scripts/demo.sh deliveries` | List captured email messages. |
| `./scripts/demo.sh deliveries --intent <ID>` | Inspect one captured message. |
| `./scripts/demo.sh stop` | Stop the demo and keep its data. |
| `./scripts/demo.sh` | Start or resume the demo. |
| `./scripts/demo.sh reset` | Remove the dedicated demo data and secrets. |

The demo binds the web port to loopback and keeps its database, files, captured
messages, and generated secrets in separate volumes. The deployment uses its
own accounts, database roles, external settings, HTTPS ingress, and SMTP
transport.

### Local demo complete. What next?

| If you want to... | Go to |
| --- | --- |
| Validate the whole repository | [`doc/GETTING_STARTED.md`](doc/GETTING_STARTED.md#5-milestone-2-repository-validation) |
| Learn the user workflow in detail | [`doc/USER_GUIDE.md`](doc/USER_GUIDE.md) |
| Start developing | [`doc/DEVELOPMENT.md`](doc/DEVELOPMENT.md) |
| Understand configuration | [`doc/CONFIGURATION.md`](doc/CONFIGURATION.md) |
| Study the architecture and contracts | [`doc/BASIC_DESIGN.md`](doc/BASIC_DESIGN.md) and [`doc/DETAILED_DESIGN.md`](doc/DETAILED_DESIGN.md) |
| Prepare a deployment | [`doc/DEPLOYMENT.md`](doc/DEPLOYMENT.md) |
| Operate or troubleshoot a running application | [`doc/OPERATIONS.md`](doc/OPERATIONS.md) |

## Validation

| Check | Command |
| --- | --- |
| Install frontend dependencies | `npm ci` |
| Type check | `npm run types:check` |
| Frontend formatting and lint | `npm run check` |
| Frontend tests | `npm run test` |
| Frontend build | `npm run build` |
| Rust formatting | `cargo fmt --all -- --check` |
| Rust lint | `cargo clippy --locked --all-targets -- -D warnings` |
| Rust unit and PostgreSQL integration tests | `cargo test --locked` |
| Rust release build | `cargo build --locked --release` |
| Container image | `docker build --tag laravel-rust-spa-reference:local .` |
| Demo Compose definition | `docker compose --file compose.demo.yaml config --quiet` |
| Deployment role separation and runtime operations | `./tests/deployment-compose.sh` |

Build the frontend assets before running the Rust integration tests. The tests
need a disposable PostgreSQL database server and `TEST_DATABASE_URL`.
The complete setup, Compose validation, and test commands are in
[`doc/DEVELOPMENT.md`](doc/DEVELOPMENT.md). CI runs these checks without
production credentials and exercises the demo startup and reset path.

## Repository structure

| Path | Contents |
| --- | --- |
| `src/` | Laravel Rust application, routes, services, models, configuration, console commands, and mail transports |
| `resources/js/` | React pages, components, frontend tests, and browser data types |
| `resources/css/`, `resources/views/` | Styles, application root document, and email template |
| `database/migrations/` | Framework and application migrations |
| `database/deployment/` | Deployment database preparation and runtime grants |
| `tests/` | Rust integration tests, test support, and deployment Compose verification |
| `scripts/` | Demo management and container entrypoint |
| `Dockerfile`, `compose.demo.yaml`, `compose.yaml` | Image build and runtime compositions |
| `doc/` | Specifications, guides, and license files |
| `.github/workflows/` | Continuous integration |

## Documentation

| Document | Responsibility |
| --- | --- |
| [`doc/REQUIREMENTS.md`](doc/REQUIREMENTS.md) | Purpose, scope, and what must exist |
| [`doc/BASIC_DESIGN.md`](doc/BASIC_DESIGN.md) | Architecture and responsibilities |
| [`doc/DETAILED_DESIGN.md`](doc/DETAILED_DESIGN.md) | Detailed implementation requirements and contracts |
| [`doc/POLICY.md`](doc/POLICY.md) | Implementation and maintenance rules |
| [`doc/GETTING_STARTED.md`](doc/GETTING_STARTED.md) | First clone through verification and the full demo |
| [`doc/USER_GUIDE.md`](doc/USER_GUIDE.md) | How to use the application, by role |
| [`doc/DEVELOPMENT.md`](doc/DEVELOPMENT.md) | Local development and validation |
| [`doc/CONFIGURATION.md`](doc/CONFIGURATION.md) | Configuration reference |
| [`doc/DEPLOYMENT.md`](doc/DEPLOYMENT.md) | Provider-neutral container deployment |
| [`doc/OPERATIONS.md`](doc/OPERATIONS.md) | Runtime behavior, recovery, and troubleshooting |

## Primary Branch

This repository uses `master` as its primary branch name.

The name is used solely as a technical identifier, following the long-standing
convention historically used by Git. It does not express or imply any
association with racism, slavery, discrimination, or any political or social
ideology.

## License

This repository is dual licensed under the
[GPL version 3](https://www.gnu.org/licenses/gpl-3.0.html) or the
[LGPL version 3](https://www.gnu.org/licenses/lgpl-3.0.html), at your option.
For full details, please refer to [doc/LICENSE.md](doc/LICENSE.md). See also
[doc/COPYING](doc/COPYING) and [doc/COPYING.LESSER](doc/COPYING.LESSER) for the
complete license texts.
