# Configuration reference

The application resolves settings through Laravel Rust configuration and its
own typed configuration section. This guide describes the settings used by
the supported demo and deployment paths. The configuration contract is in
[`DETAILED_DESIGN.md`](DETAILED_DESIGN.md), section 10. The definitions are
[`compose.demo.yaml`](../compose.demo.yaml), [`compose.yaml`](../compose.yaml),
[`.env.example`](../.env.example), and the Rust configuration and startup code.

## 1. Runtime modes

| Property | Demo | Deployment |
| --- | --- | --- |
| `APP_MODE` | `demo` | `deployment` (application default) |
| Browser origin | `http://127.0.0.1:8000` | Explicit canonical HTTPS origin |
| Accounts | Fixed sample identities | Operator-provisioned accounts |
| Database | Dedicated local demo volume | Dedicated database with separate login roles |
| Session cookie | Secure disabled on loopback HTTP | Secure enabled |
| Trusted forwarding | Empty list | Explicit ingress peer addresses |
| Mail | Private local capture | Verified TLS SMTP |
| Reminder period | 60 seconds by default | 86400 seconds by default |

Both paths run production application configuration with debug disabled,
encrypted database sessions, the database cache, and the database queue.
The demo is not a deployment profile. Do not mix databases, identities,
credentials, private volumes, or mail settings between modes.

## 2. Deployment Compose inputs

Copy [`.env.example`](../.env.example) to an untracked `.env` file next to
`compose.yaml`. Supply the actual values for the environment. The demo does
not need this file. Values inherited from the shell can override Compose
file inputs, so use the intended environment when starting a service.

| Variable | Requirement | Purpose | Secret |
| --- | --- | --- | --- |
| `APP_URL` | Required | Canonical public HTTPS origin | No |
| `APP_KEY` | Required | Persistent framework encryption key | Yes |
| `REFERENCE_WEB_BIND` | Required | Host address on which the ingress reaches the web port | No |
| `REFERENCE_TRUSTED_PROXIES` | Required | Literal ingress peer addresses as seen by the web process | No |
| `POSTGRES_USER` | Required | Bootstrap administrator login for PostgreSQL initialization | No |
| `POSTGRES_PASSWORD` | Required | Bootstrap administrator password | Yes |
| `POSTGRES_DB` | Required | Dedicated database name | No |
| `DATABASE_URL` | Runtime services only | Connection URL for `reference_runtime` | Yes |
| `REFERENCE_MIGRATION_DATABASE_URL` | Migration service only | Connection URL for `reference_migrator` | Yes |
| `MAIL_FROM_ADDRESS` | Required | Notification sender email address | No |
| `MAIL_FROM_NAME` | Required | Notification sender display name | No |
| `REFERENCE_SMTP_HOST` | Required | SMTP endpoint host | No |
| `REFERENCE_SMTP_PORT` | Required | SMTP TCP port, 1 through 65535 | No |
| `REFERENCE_SMTP_TLS` | Required | `starttls` or `implicit` | No |
| `REFERENCE_SMTP_USERNAME` | Optional pair | SMTP authentication username | Treat as private |
| `REFERENCE_SMTP_PASSWORD` | Optional pair | SMTP authentication password | Yes |
| `LOG_LEVEL` | Default `info` | Application log verbosity | No |

The database initialization inputs configure the PostgreSQL service. Choose
an administrator name other than `reference_migrator` or `reference_runtime`.
The ordinary web, worker, scheduler, and tool services receive the runtime
URL as `DATABASE_URL`. The migration service receives its separate URL under
the same name inside its container. The other URL may be omitted for a
service-specific invocation. A selected deployment application container
with its own URL unset or empty exits with code 1 before starting the binary.
There is no automatic fallback to another database role. The shared Compose
inputs other than those URLs still apply when Compose evaluates the definition.

Connection URLs must identify the configured database and correct login role.
For the supplied Compose database, the host is `postgres` and the port is
5432. Percent-encode characters in credentials that need escaping in a URL.
Do not use the bootstrap administrator for application runtime or migration.
Follow [`DEPLOYMENT.md`](DEPLOYMENT.md) to prepare the database roles.

## 3. Application and framework settings

The following values describe the supported runtime configuration inside the
application process. Many are supplied by the Compose definitions and are
not additional `.env.example` inputs.

| Setting | Supported value |
| --- | --- |
| `APP_NAME` | `Request Approval Reference` in the supplied compositions |
| `APP_MODE` | `demo` or `deployment` |
| `APP_ENV`, `APP_DEBUG` | `production`, `false` |
| `APP_KEY` | Valid generated encryption key |
| `APP_URL` | Demo loopback origin or explicit canonical deployment origin |
| `DB_CONNECTION` | `postgres` |
| `DATABASE_URL` | The selected process's PostgreSQL URL |
| `SESSION_DRIVER` | `database` |
| `SESSION_LIFETIME` | `120` minutes |
| `SESSION_ENCRYPT` | `true` in both modes |
| `SESSION_SECURE_COOKIE` | `false` in demo, `true` in deployment |
| `SESSION_SAME_SITE` | `lax` |
| `SESSION_HTTP_ONLY` | `true` |
| `SESSION_PATH` | `/` |
| `SESSION_DOMAIN` | Unset |
| `CACHE_STORE` | `database` |
| `QUEUE_CONNECTION` | `database` |
| `MAIL_MAILER` | `capture` in demo, `smtp` in deployment |
| `MAIL_FROM_ADDRESS`, `MAIL_FROM_NAME` | Explicit valid sender. Demo uses `reference@example.test` and `Reference Application`. |
| `SERVER_HOST`, `SERVER_PORT` | `0.0.0.0`, `8000` inside the supplied application image |
| `APP_BASE_PATH` | `/app` inside the supplied image |

The frontend uses the application's own origin through Inertia. There is no
separate browser API base URL or frontend authentication service to configure.
Settings that contain credentials are server-side inputs and must not be
placed in browser assets.

### 3.1 Application-owned settings

| Key | Requirement or default | Meaning |
| --- | --- | --- |
| `REFERENCE_PRIVATE_STORAGE_ROOT` | Required absolute path | Private attachment root outside public assets. Both supplied compositions use `/var/lib/reference/private`. |
| `REFERENCE_MAIL_CAPTURE_ROOT` | Required only in demo | Separate private capture directory outside public assets. Demo uses `/var/lib/reference/capture`. Deployment forbids this setting. |
| `REFERENCE_TRUSTED_PROXIES` | Required in deployment, unset or blank in demo | Trusted peer IP addresses |
| `REFERENCE_SMTP_HOST` | Required in deployment | SMTP host |
| `REFERENCE_SMTP_PORT` | Required in deployment | Positive TCP port |
| `REFERENCE_SMTP_TLS` | Required in deployment | Verified STARTTLS or implicit TLS |
| `REFERENCE_SMTP_USERNAME`, `REFERENCE_SMTP_PASSWORD` | Both or neither in deployment, absent in demo | Optional mail authentication credentials |
| `REFERENCE_REMINDER_AFTER_SECONDS` | Positive integer, default 60 in demo or 86400 in deployment | Time a submitted request must wait before becoming reminder-eligible |

Readiness checks resolve symbolic links in existing path components before
probing private storage. The attachment and demo capture roots must remain
outside the public asset directory, and neither private root may contain the
other. Separate directories that have not been created yet are supported.
Keep the same separation in the deployment's mount configuration.

The supplied Compose definitions use the default reminder periods. The
application supports the explicit reminder setting through its process
configuration. Adding it only to the Compose `.env` file does not forward
it into a container because the supplied environment maps do not expose it.
For an intentionally customized process configuration, retain the same
positive-integer contract. The scheduler interval, retry schedule, claim
lease, upload limits, and pagination are fixed by the detailed design, not
additional tuning inputs.

### 3.2 Deployment origin and trusted ingress

Use a canonical HTTPS origin with no credentials, path, trailing slash,
query, or fragment. A nondefault port is allowed. For example:

```text
https://reference.example.test
https://reference.example.test:8443
https://[2001:db8::10]:8443
```

The application checks the original setting and the effective framework
value against the parsed origin. Use the canonical spelling, including the
normal representation of the host and port. The application refuses a
noncanonical value rather than silently repairing it.

Set `REFERENCE_TRUSTED_PROXIES` to the actual one or more literal IPv4 or
IPv6 ingress peer addresses, separated by commas. Surrounding whitespace
is trimmed and repeated normalized addresses are accepted once. Do not use
hostnames, CIDR ranges, wildcards, ports, empty entries, or unspecified
addresses. The setting describes the peer of the web process, which need
not be the public address of the ingress. Configure the network so that
only the intended ingress reaches the deployment web endpoint. It must
replace client-supplied forwarding headers with its own trusted information.
If the peer address changes, update the setting and restart the affected
processes. Demo mode uses an explicitly empty trust list and rejects
nonempty proxy settings.

### 3.3 Mail transport

Use the SMTP host, port, TLS mode, and optional credential pair specified by
your mail service. The application verifies TLS certificates and requires TLS
before credentials or message content are sent. It has no plaintext fallback.
Set both credential fields or neither. Certificate or connection failures
are asynchronous delivery outcomes. They do not by themselves make an
otherwise valid business mutation fail.

Supply a DNS host name or an IP address for the SMTP host. Use a separate
numeric port and omit the scheme, credentials, path, and port from the host.
Provide an explicit valid sender email address and a nonempty display name
without control characters. The application validates these values and builds
the selected TLS transport at startup without connecting to the SMTP server.
A structurally valid configuration can pass readiness even while the mail
server is unavailable. Actual SMTP connectivity and certificate verification
are checked during delivery.

## 4. Secrets and persistent configuration

Generate an application key from 32 random bytes encoded in Base64 with the
`base64:` prefix. Keep the key stable across process restarts and database
restoration. Changing the key is not a routine restart operation. Preserve
it securely outside the repository and separately from database backups.

The container entrypoint supports `APP_KEY_FILE` and `DATABASE_URL_FILE` as
paths to files containing the corresponding settings. When set, these values
are read before the binary starts and replace the corresponding environment
values. The entrypoint removes the file-path variables before executing the
binary. The demo uses this mechanism with its generated local secret volume.
The supplied deployment composition uses external environment values and does
not pass the demo's secret files to its services.

Keep filled `.env` files, database connection URLs, passwords, private keys,
and private message and attachment contents out of tracked files, logs shared
with others, and pull request metadata. The fixed demo password is public
sample data and must never be a deployment credential.

## 5. Validate configuration

With the appropriate database and storage prepared, run the application
readiness check through its ordinary tool service:

```sh
docker compose run --rm tool reference:check
```

The check covers mode, configuration, migrations, account invariants, database
access, and applicable private storage access. For deployment, run it after
account provisioning and grants. The demo startup script runs its own check
before starting the long-lived roles.

A valid Compose expansion alone does not establish valid application
configuration or usable credentials. See [`DEPLOYMENT.md`](DEPLOYMENT.md)
for startup order and [`OPERATIONS.md`](OPERATIONS.md) for runtime failures.
