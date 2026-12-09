# Deployment guide

How to run the reference application outside the local demo using the
provider-neutral container composition. The application uses a dedicated
PostgreSQL database, persistent private storage, an operator-managed HTTPS
ingress, and a configured SMTP service. It does not automatically create
cloud infrastructure or deploy through CI.

For local evaluation without external services, use
[`GETTING_STARTED.md`](GETTING_STARTED.md). Settings are described in
[`CONFIGURATION.md`](CONFIGURATION.md) and recovery procedures in
[`OPERATIONS.md`](OPERATIONS.md).

## 1. Prerequisites

- Git, Docker Engine with BuildKit, Docker Compose v2, and network access to
  the pinned base images and package registries when building the image.
- A host and persistent volumes suitable for the application and PostgreSQL.
- A public HTTPS origin, certificate, and ingress that can reach the web
  process. The operator establishes the access and forwarding boundary.
- SMTP endpoint, sender, TLS mode, and credentials if the service needs them.
- Distinct credentials for database administration, migration, and ordinary
  application execution, and a generated persistent application key.

The supplied definition is for one application with a dedicated database.
It does not establish a managed high-availability database, distributed
storage, automated failover, or an ingress implementation. The operator
is responsible for those external services when applicable.

## 2. Runtime composition

| Service | Responsibility |
| --- | --- |
| `postgres` | Persistent PostgreSQL 17.12, initialized with the bootstrap administrator |
| `migrate` | One-shot native migration command, using `reference_migrator` |
| `tool` | One-shot account provisioning, readiness, and operator commands using `reference_runtime` |
| `web` | Laravel Rust HTTP and Inertia pages using `reference_runtime` |
| `worker` | Native database queue processing using `reference_runtime` |
| `scheduler` | Native scheduled tasks using `reference_runtime` |

The application services use the same locally built image. The image runs as
an unprivileged account and includes the compiled binary, built assets,
views, and CA certificates. The long-lived application processes are
configured to restart after an unexpected stop. The worker has a 150-second
shutdown grace period.

PostgreSQL and private attachment files live in the separate `database` and
`files` volumes of the deployment project, whose default name is `reference`.
No database port is published. The host web binding is supplied explicitly.
Do not use the demo project name or volumes for deployment. The `tool` and
`migrate` services are explicit one-shot operations in the `tools` profile.

## 3. Prepare configuration and build

```sh
git clone https://github.com/id774/laravel-rust-spa-reference.git
cd laravel-rust-spa-reference
cp .env.example .env
```

Keep `.env` untracked and restrict access to it. Edit it to supply the
settings in [`CONFIGURATION.md`](CONFIGURATION.md). Generate a persistent
application encryption key from 32 random bytes in Base64, prefixed with
`base64:`. Use a trusted local random generator. For example, with the
OpenSSL CLI available, this command prints a new key for private handling:

```sh
printf 'base64:%s\n' "$(openssl rand -base64 32)"
```

Do not publish the generated value or put it in a command-line argument.
Record it in the private settings and preserve a protected copy separately.
Use distinct randomly generated database passwords and operator-provisioned
account passwords.

Set `DATABASE_URL` to the login URL for `reference_runtime` and
`REFERENCE_MIGRATION_DATABASE_URL` to the URL for `reference_migrator`.
Both target the configured `POSTGRES_DB` on service host `postgres` at port
5432. Use URL escaping where needed. `POSTGRES_USER` must be a different
bootstrap administrator. The deployment composition supplies the database
URL appropriate to each selected application service. You may omit the
other URL for a service-specific invocation. All other required Compose
inputs still apply. See the configuration reference for the full input list.

Validate the complete configuration without printing resolved secrets, then
build the application image:

```sh
docker compose config --quiet
docker build --tag laravel-rust-spa-reference:local .
```

The first build downloads the selected dependencies and pinned base images.
A successful image build is not a readiness or deployment check.

## 4. Database preparation and migration

The initial preparation procedure applies to a dedicated database before
its initial application migration. It does not transfer existing objects
owned by a prior bootstrap administrator. An existing externally prepared
database must already have equivalent ownership and grants. Do not use
this procedure as an automatic migration from a different ownership model.

### 4.1 Prepare the roles once

Start the database and execute the supplied preparation script as the
bootstrap administrator:

```sh
docker compose up -d --wait postgres
docker compose exec -T postgres sh -c \
    'exec psql -X -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"' \
    < database/deployment/prepare.sql
```

The script creates `reference_migrator` and `reference_runtime` as distinct
non-superuser login roles, establishes the migration role's ownership of the
application schema, and restricts ordinary access. It is a one-time setup
script. Do not rerun it against a database that already has the roles.

Set their passwords interactively using psql:

```sh
docker compose exec postgres sh -c \
    'exec psql -X -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"'
```

In that session, enter the following commands and supply the corresponding
passwords when prompted:

```text
\password reference_migrator
\password reference_runtime
\q
```

The passwords must match the two connection URLs. Do not put plaintext
passwords into the tracked preparation or grant scripts.

### 4.2 Apply migrations and grant runtime access

```sh
docker compose run --rm migrate
docker compose exec -T postgres sh -c \
    'exec psql -X -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"' \
    < database/deployment/grants.sql
```

The migration service runs the native `migrate --force` command using the
migration login. The migration role owns the schema and application objects.
The grant script provides the runtime role with the required data operations
on application and framework tables and usage of the appropriate sequences.
It does not grant schema ownership, database administration, truncation, or
permission delegation. The runtime role reads the migration registry and
inserts audit records without permission to rewrite those records.

Apply grants after migration and before ordinary application commands.
For a subsequent deployment with current data, follow section 8. The
initial migration path must not be replaced with a destructive refresh.

## 5. Provision accounts and check readiness

Create at least one non-demo account for each role. Replace the sample
addresses and names below with the intended identities for your environment.
Each command prompts for a password in an interactive terminal.

```sh
docker compose run --rm tool reference:create-user \
    --email requester@deployment.example.test --name 'Requester' --role REQUESTER
docker compose run --rm tool reference:create-user \
    --email approver@deployment.example.test --name 'Approver' --role APPROVER
docker compose run --rm tool reference:create-user \
    --email administrator@deployment.example.test --name 'Administrator' --role ADMINISTRATOR
```

Use actual authorized recipient addresses in a real mail-enabled environment.
The password must be 12 through 72 UTF-8 bytes. The command also accepts a
password on standard input when used noninteractively. Do not expose it in a
command argument or log. Account creation rejects invalid input, duplicate
normalized addresses, and the fixed demo identifiers. The command does not
modify an existing account. The deployment must not contain demo-marked
accounts.

Run the ordinary readiness check:

```sh
docker compose run --rm tool reference:check
```

This must succeed before starting the long-lived application services.
A migration login is not needed by this command, and it must not be used
instead of the runtime role to avoid an access failure.

## 6. HTTPS ingress and process startup

Set `APP_URL` to the canonical HTTPS origin used by browsers. Configure
`REFERENCE_WEB_BIND` to the host address the ingress uses to reach port 8000,
and `REFERENCE_TRUSTED_PROXIES` to the actual ingress peer IP addresses as
seen by the web process. These peer addresses depend on the real network,
including any container bridge or proxy path. Do not assume that the public
proxy address is the address seen inside the container.

The ingress terminates TLS, forwards the application's routes and assets,
and replaces untrusted client forwarding headers with connection information
it controls. The network must allow only that ingress to reach the web
endpoint. Preserve the intended origin and HTTPS information. The web
server uses Secure session cookies in deployment. Do not expose the private
storage or PostgreSQL service as a public endpoint.

With configuration, migration, grants, and accounts prepared, run:

```sh
docker compose up -d --wait web worker scheduler
docker compose ps
```

From an authorized client, request `/up` through the actual configured HTTPS
origin. For example, if the configured origin is
`https://reference.example.test`, use its `/up` URL. Expect HTTP 200 and
`{"status":"ok"}`. If the required web readiness checks fail, the response
is HTTP 503 with `{"status":"unavailable"}`. Inspect the application logs
and run `reference:check` if startup or readiness fails.

Verify that the worker and scheduler are running and processing durable
intents. A ready web process does not prove that SMTP delivery or scheduled
work succeeds. Follow the operations reference for those observations.

## 7. Deployment acceptance

Use provisioned accounts and authorized sample data to verify the normal
workflow through the configured HTTPS origin:

- Sign in using each role and confirm its permitted navigation and actions.
- Create and edit a draft, upload and download a sample attachment, and
  submit the request.
- Approve or reject submitted requests and inspect their audit history.
- Inspect the notification states and observe SMTP acceptance for the
  authorized test recipients. Verify the detail links use the configured
  HTTPS origin.
- Confirm the runtime login is restricted and the migration login is separate.
- Confirm normal container replacement preserves PostgreSQL and private files.

Only perform such checks against a deliberately prepared environment where
the sample operations are authorized. The repository's local tests do not
contact production SMTP or establish a public HTTPS ingress.

## 8. Stop, update, and migrate

Use the following command for a normal application shutdown:

```sh
docker compose stop web worker scheduler
```

The data volumes are retained. Do not use `down --volumes` or the demo reset
command on a deployment. Before a planned migration, stop the writing
processes and other application commands and take a consistent backup as
described in [`OPERATIONS.md`](OPERATIONS.md#7-backup-and-restoration).

Build the intended application image, then repeat the migration and grant
commands from section 4.2. The preparation script is not part of subsequent
migrations. A repeat migration against a current database reports that no
migrations are pending. Preserve the existing role ownership and data.

Run `reference:check` through the ordinary tool service. Start the web,
worker, and scheduler again only after the migration and readiness checks
succeed. Recheck the HTTPS health endpoint and processing progress. An
unrecoverable migration or restore failure requires inspection of the
retained database and backup, not a destructive refresh.

The repository does not automatically deploy an image when CI succeeds.
The operator chooses the checkout and deployment timing and retains the
configuration and backups needed to recover the environment.
