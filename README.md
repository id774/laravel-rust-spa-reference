# laravel-rust-spa-reference

A reference application for transactional business single-page applications
using Laravel Rust, Inertia, React, TypeScript, and PostgreSQL. It demonstrates
request and approval workflows, private attachments, audit history,
asynchronous email delivery, and scheduled work in one application.

## Local demonstration

Install Docker Engine and Docker Compose v2, then run the following command
from the repository root:

```sh
./scripts/demo.sh
```

Open <http://127.0.0.1:8000> in your browser. The demonstration uses local
PostgreSQL, persistent private storage, and local email capture. It does not
require a cloud account or an external mail service.

| Role | Email |
| --- | --- |
| Requester | `requester@example.test` |
| Approver | `approver@example.test` |
| Administrator | `administrator@example.test` |

The password for these local demonstration accounts is `ReferenceDemo123!`.
These accounts are for the local demonstration only and are not deployment
credentials.

Use the Requester account to create a draft, add an attachment, and submit a
request. Use the Approver account to approve or reject a submitted request.
Use the Administrator account to inspect requests and their audit history.

```sh
./scripts/demo.sh status
./scripts/demo.sh deliveries
./scripts/demo.sh stop
```

Stopping and starting the demonstration preserves its data. To remove the
local demonstration data explicitly, use the following command:

```sh
./scripts/demo.sh reset
```

This command removes the dedicated demonstration database, file, mail capture,
and secret volumes. It does not target deployment data.

## Verification

The repository pins its toolchain, dependencies, and images. `Cargo.lock` and
`package-lock.json` record the complete set of resolved dependencies and their
relationships.

| Component | Version |
| --- | --- |
| Rust toolchain | 1.99.0 with rustfmt and Clippy, selected by `rust-toolchain.toml` |
| Laravel Rust | `laravel-rust` 0.3.0 with the `database-postgres` feature |
| SMTP client | Lettre 0.11.24 with Tokio and Rustls |
| React and React DOM | 19.3.1 |
| Inertia React and Inertia Vite | 3.8.0 |
| TypeScript | 5.9.3 |
| Tailwind CSS and its Vite plugin | 4.3.5 |
| Vite Plus | 1.8.0, with Vitest 5.1.1 |
| Node.js | 24.23.0 with npm 11.21.3 |
| PostgreSQL image | `postgres:17.12` |
| Frontend build image | `node:24.23.0-trixie-slim` |
| Rust build image | `rust:1.99.0-slim-trixie` |
| Runtime image | `debian:trixie-slim` |

The `Dockerfile`, both Compose files, and the CI workflow pin each image by
digest.

### Prerequisites

- Docker Engine and Docker Compose v2, for PostgreSQL, the container build, and
  the local demonstration.
- Rust through rustup. Run `rustup toolchain install` in the repository to
  install the pinned toolchain.
- Node.js 24.23.0 with npm.
- curl, which `./scripts/demo.sh` uses for its health check.

### Frontend checks

Install the dependencies specified in the lockfile, check types, formatting, and
code quality, run the frontend tests, and build the production assets:

```sh
npm ci
npm run types:check
npm run check
npm run test
npm run build
```

### Rust checks and tests

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
```

The test suite contains unit tests and integration tests in `tests/`. The
integration tests run the compiled application as web, worker, scheduler, and
command processes, and send real HTTP requests to it. Each test creates its own
database on a PostgreSQL 17 server and uses temporary private storage and mail
capture directories in the Cargo target directory. The notification tests also
start a local SMTP endpoint with STARTTLS and implicit TLS and generated test
certificates. No external mail service or credential is needed. Run
`npm run build` first, because the web role serves the built assets.

Start a disposable PostgreSQL server on the loopback address, run the tests and
the release build, and remove the server afterward:

```sh
docker run --detach --name reference-test-postgres \
  --publish 127.0.0.1:55432:5432 \
  --env POSTGRES_USER=reference --env POSTGRES_HOST_AUTH_METHOD=trust \
  postgres:17.12
export TEST_DATABASE_URL=postgres://reference@127.0.0.1:55432/postgres
cargo test --locked
cargo build --locked --release
docker rm --force reference-test-postgres
```

The test account must be allowed to create databases. To run one group of
integration tests, name its file, for example
`cargo test --locked --test notifications`.

### Container and migration checks

Build the image and validate the Docker Compose configuration for the
demonstration:

```sh
docker build --tag laravel-rust-spa-reference:local .
docker compose --file compose.demo.yaml config --quiet
```

`./scripts/demo.sh` runs the migrations against the demonstration database on
every start. The first start reports the migrations that ran, and a later start
reports that none are pending. The `workflow` integration tests also check the
schema of an empty database and a database on which the migrations have already
run.

### Local demonstration acceptance

Start the demonstration with `./scripts/demo.sh` and use the three accounts in a
browser:

1. As the Requester, create and edit a draft, attach a PDF, PNG, or JPEG file,
   download it, and submit the request. Create and submit two more requests.
2. Confirm that the Approver cannot open a draft and that the Administrator
   cannot change a submitted request.
3. Run `./scripts/demo.sh deliveries` until it lists the submission messages to
   the Approver. The scheduler and worker process them within a minute or two.
4. As the Approver, approve one request and reject another with a reason. The
   deliveries then include the decision messages to the Requester. Show one
   message with `./scripts/demo.sh deliveries --intent <ID>`.
5. Leave the third request submitted until the deliveries list its reminder,
   a few minutes after submission. Subsequent scans do not create a second
   reminder. Then approve or reject the request.
6. As the Administrator, review the requests and the audit log.
7. Run `./scripts/demo.sh stop` and `./scripts/demo.sh`, and confirm that the
   requests, the attachment, the audit history, and the captured messages are
   still present.
8. Run `./scripts/demo.sh reset` and confirm that only the `reference-demo`
   volumes are removed. The next start creates a new, empty demonstration.

`./scripts/demo.sh status` shows the running containers and the notification
states at any point.

### Continuous integration

The GitHub Actions workflow in `.github/workflows/ci.yml` runs on pushes to
`master` and on pull requests without production credentials. It runs the
frontend checks, the Rust checks and tests against a PostgreSQL 17.12 service,
the release build, the container build, Compose validation, and a start, status
check, and reset of the local demonstration.

## Specifications

- [Requirements](doc/REQUIREMENTS.md)
- [Basic design](doc/BASIC_DESIGN.md)
- [Detailed design](doc/DETAILED_DESIGN.md)
- [Implementation and maintenance policy](doc/POLICY.md)

## Primary Branch

The primary branch is `master`.

## License

This software is available under either the GNU General Public License version
3 or the GNU Lesser General Public License version 3. See
[LICENSE.md](doc/LICENSE.md), [COPYING](doc/COPYING), and
[COPYING.LESSER](doc/COPYING.LESSER).
