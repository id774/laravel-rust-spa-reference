# Operations reference

How to inspect and operate the running application, recover from ordinary
failures, and preserve its durable data. The deployment and demo use the
same business services but different external settings and mail transports.
See [`DEPLOYMENT.md`](DEPLOYMENT.md) for initialization and
[`CONFIGURATION.md`](CONFIGURATION.md) for settings.

## 1. Health and process state

The web health endpoint requires no authenticated session:

| Endpoint | Result | Meaning |
| --- | --- | --- |
| `GET /up` | HTTP 200, `{"status":"ok"}` | The web readiness checks succeed. |
| `GET /up` | HTTP 503, `{"status":"unavailable"}` | A required web readiness check fails. |

The endpoint checks configuration and access to the database and applicable
private storage. It does not send mail or establish worker and scheduler
progress. Its response contains no configuration values or account details.
Startup of long-lived processes also checks applied migrations and account
invariants. Inspect the actual application roles separately.

For deployment, run from the repository root:

```sh
docker compose ps
docker compose run --rm tool reference:check
docker compose logs --tail=100 web worker scheduler postgres
```

Check `/up` through the configured HTTPS origin. The one-shot check covers
configuration, migrations, accounts, database, and private storage. A missing
service-specific database URL prevents the selected container from starting.
For demo use `./scripts/demo.sh status` and its loopback health endpoint.

## 2. Logging and audit history

The application emits operational logs through its Rust logging mechanism.
Use the container logs to inspect process errors, scheduler activity,
notification recovery, and storage failures. The application records safe
failure categories and identifiers needed to investigate individual operations.
A correlation identifier on an unexpected browser failure can help associate
that failure with its operational record.

At the normal information log level, HTTP responses, delivery jobs, and
scheduled tasks produce structured completion events on standard error. Each
includes a correlation identifier, operation, result, and duration in
milliseconds. HTTP events include the response status. Job and task events
include the applicable intent or task identifiers. A scheduled scan with
failed dispatches or deferred storage cleanup reports a partial failure even
when the scheduler can continue. Use the correlation identifier and safe
failure category to relate an unsuccessful operation to its diagnostic events.

The business audit log is stored in PostgreSQL. Each successful request
mutation records the actor, request, operation, time, revision, transition,
and relevant changes. A successful mutation and its corresponding audit
record commit together. Audit records are immutable. The Administrator's
browser view is a read-only business history, not a replacement for process
logs. It does not expose every request or operational event.

Do not share credentials, connection URLs, session contents, message bodies,
private paths, or attachment contents when collecting diagnostic information.
The demo delivery inspection command intentionally displays local sample
message content. Restrict access to that output and the capture volume.

## 3. Notification delivery and recovery

The database records an intent as part of a successful business transaction.
The scheduler reserves due intents and dispatches native queue jobs. The
worker claims an eligible intent, performs the configured transport operation
outside the transaction, and records the outcome using the active claim token.
The durable intent, rather than the native failed-job list, is the authority
for delivery state.

### 3.1 Inspect notification state

```sh
docker compose run --rm tool reference:notification-status
docker compose run --rm tool reference:notification-status --status FAILED --limit 50
```

The command lists the intent and request IDs, event kind, recipient ID, state,
attempt count, next attempt time, and safe failure category. It lists up to 50
of the newest records by default. The limit accepts 1 through 1000, and the
optional state must be one of the following:

| State | Meaning |
| --- | --- |
| `PENDING` | Awaiting initial delivery, dispatch recovery, or a scheduled retry. |
| `PROCESSING` | A worker holds an active or recoverable delivery claim. |
| `SENT` | The transport accepted delivery and the result was recorded. |
| `FAILED` | The delivery cycle exhausted its attempts or encountered a permanent failure. |
| `CANCELLED` | A reminder is no longer eligible for delivery. |

A recorded successful SMTP delivery means the configured SMTP service accepted
it. It does not establish mailbox delivery or that the recipient read the
message.

### 3.2 Automatic recovery and retries

The scheduler runs reminder creation, notification recovery and dispatch,
and attachment cleanup once per minute in UTC. A temporary delivery failure
schedules a retry after five minutes on the first attempt and fifteen minutes
on the second. A third recoverable failure or a permanent failure ends that
cycle in `FAILED`. The normal cycle allows at most three delivery attempts.

| Failure category | Interpretation |
| --- | --- |
| `SMTP_TEMPORARY` | Temporary SMTP rejection (4xx response). |
| `SMTP_PERMANENT` | Permanent SMTP rejection (5xx response) or invalid permanent transport or recipient configuration. |
| `TRANSPORT_UNAVAILABLE` | A recoverable TLS, connectivity, timeout, or local capture failure. |
| `INTERRUPTED` | A processing claim expired before its delivery result was recorded. |

An unsuccessful queue dispatch leaves the intent pending with a two-minute
reservation. A later recovery scan can dispatch it once that reservation
expires. A claimed job has a 120-second lease, a 60-second job timeout, and a
30-second transport bound. A live claim is not reset by another recovery scan.
A worker interrupted after external acceptance but before recording success
can cause a duplicate email on recovery. Stable message identifiers help
identify repeated attempts. External exactly-once delivery is not guaranteed.

### 3.3 Operator recovery

Ordinary recoverable failures are handled by the scheduler. To inspect or
trigger the existing operations explicitly, use the runtime tool service:

```sh
docker compose run --rm tool reference:reminders
docker compose run --rm tool reference:recover-notifications
docker compose run --rm tool reference:cleanup-attachments
```

These commands process eligible durable state, and do not bypass the retry,
claim, or cleanup rules. Inspect their counts and exit status. The recovery
command exits 1 if it encounters dispatch failures. The attachment cleanup
command exits 1 if it has deferred storage failures. An empty eligible set
is a successful operation.

After identifying and correcting a persistent transport problem, an operator
can explicitly retry a single `FAILED` intent. First inspect the status
list, then use the actual failed intent ID. For example, if that ID is 42:

```sh
docker compose run --rm tool reference:retry-notification 42
```

The command starts a new bounded delivery cycle for an eligible failed
intent. It refuses other states. If the intent is a reminder whose request
is no longer submitted, it cancels the reminder instead of making it due.
Do not replay native failed queue jobs to bypass the durable intent rules.
Do not manually change claims, counters, or delivery states in PostgreSQL.

## 4. Scheduler and reminders

The scheduler creates one `first-reminder` occurrence per eligible submitted
request and recipient after the configured waiting period. The default is
24 hours in deployment and 60 seconds in demo. The minute-by-minute scan
and asynchronous worker mean the actual send time may be later.

If reminders or notification delivery stop progressing, inspect the scheduler
and worker processes and their logs. Check database access and the durable
intent states. Once the scheduler resumes, it queries the existing database
and processes eligible state without needing a fresh submission or a new
reminder occurrence. A terminal decision cancels pending reminders. An
already claimed reminder can finish after the decision.

## 5. Private attachment storage

The application owns the private files and their PostgreSQL registry. Do not
serve the storage volume directly over HTTP. The private storage root in the
supplied deployment is `/var/lib/reference/private`. Application objects are
stored under `attachments/` using generated storage keys, not display names.

| Registry state | Meaning |
| --- | --- |
| `STAGING` | A pending upload may leave an unreferenced object subject to recovery. |
| `LIVE` | A committed attachment object is available through the authorized application. |
| `DELETE_PENDING` | Attachment metadata was removed and the object awaits physical cleanup. |

A staging entry becomes cleanup-eligible after one hour. A committed removal
makes the attachment inaccessible immediately. Cleanup processes only due,
unreferenced staging or pending-deletion objects, skips locked operations,
and retries storage failures after five minutes. A missing file is equivalent
to completed physical deletion for eligible cleanup. Cleanup does not delete
live or referenced objects, or scan arbitrary unregistered files.

For an unavailable or missing required attachment, inspect storage access and
the relationship between database metadata and the retained file volume.
Restore a consistent backup when necessary. Do not fabricate a successful
empty download or delete database metadata to hide an access error.

## 6. Database migrations and account operations

Database administration, schema migration, and ordinary runtime use distinct
login roles in deployment. Follow the preparation and migration procedure in
[`DEPLOYMENT.md`](DEPLOYMENT.md). Apply migrations and grants explicitly before
starting the application. A normal deployment update uses the migration and
grant operations only, not the one-time role preparation script.

The ordinary `tool` service uses the restricted runtime role. The
`reference:create-user` command provisions one non-demo account and reads its
password from standard input. Existing accounts are not overwritten. Maintain
at least one account for each role. The local demo uses the mode-restricted
`reference:seed-demo` command instead. Never seed demo accounts into a
deployment database.

## 7. Backup and restoration

The supported baseline backup is an offline, consistent set of the dedicated
PostgreSQL database and its private attachment storage. Preserve the exact
application key separately, together with the deployment configuration,
image or source baseline, and database role information. A database dump alone
cannot restore private attachment contents. A file archive alone cannot restore
request state or the attachment registry.

### 7.1 Create a consistent backup

Choose a maintenance period. Stop the web, worker, and scheduler and ensure
no other application commands or processes can write to the database or
private storage. Keep PostgreSQL running for the database dump. Use a new,
private backup directory outside the repository, with sufficient free space.
The following example uses a directory named `reference-backup` in your home
directory. Choose another unused name for each backup.

```sh
umask 077
backup="$HOME/reference-backup"
mkdir "$backup"
docker compose stop web worker scheduler
docker compose exec -T postgres sh -c \
    'exec pg_dump -Fc -U "$POSTGRES_USER" -d "$POSTGRES_DB"' \
    > "$backup/database.dump"
docker compose run --rm -T --no-deps --entrypoint tar tool \
    -C /var/lib/reference/private -cf - . > "$backup/private.tar"
```

Run these commands in order and check the result of each command before
continuing. The dump includes the application schema, object ownership,
grants, and data, but does not create cluster login roles or retain their
passwords. The file archive is read from the private volume using the same
application user. Keep the two files as a single backup set. Preserve the
application key and externally supplied credentials separately. Restrict
access to the backup because it includes private business and account data.

Check that the dump and archive can be read:

```sh
docker compose exec -T postgres pg_restore --list < "$backup/database.dump"
docker compose run --rm -T --no-deps --entrypoint tar tool -tf - \
    < "$backup/private.tar"
```

These listing checks do not establish a complete restoration. Verify the
backup by restoring it into an isolated environment before relying on it.
After backup, run the normal readiness check and restart the application
roles when the maintenance period ends.

### 7.2 Restore a backup into an isolated or replacement deployment

Use a dedicated empty destination database and empty private storage volume
with the corresponding application baseline. Preserve the original backup
and existing deployment volumes. Do not overwrite a running database or
restore into the demo. Use the destination's Compose settings and keep its
web, worker, and scheduler stopped. Prepare the bootstrap administrator,
`reference_migrator`, and `reference_runtime` as in deployment section 4.1.
Use the same database role names as in the source environment, including
the bootstrap administrator name, and set their passwords to match the
destination configuration. Use the original application encryption key.
Do not run application migrations or provision
new accounts before restoring the database dump.

From the destination checkout, with `backup` pointing to the retained backup
directory and the prepared destination PostgreSQL service running:

```sh
docker compose exec -T postgres sh -c \
    'exec pg_restore --exit-on-error --single-transaction -U "$POSTGRES_USER" -d "$POSTGRES_DB"' \
    < "$backup/database.dump"
docker compose run --rm -T --no-deps --entrypoint sh tool -c \
    'entries=$(ls -A /var/lib/reference/private) && test -z "$entries" && exec tar -xpf - -C /var/lib/reference/private' \
    < "$backup/private.tar"
```

The archive extraction refuses a nonempty destination directory. Check each
exit status. If either restoration step fails, leave the application stopped
and inspect the destination and backup. Do not resume a partially restored
application. Restore into an empty, deliberately prepared destination rather
than removing retained volumes to make restoration succeed.

Apply the migration and grant commands in deployment section 4.2 for the
restored application baseline. Before starting the worker and scheduler,
account for possible repeated deliveries from an older database snapshot.
Use an isolated transport configuration for a restoration exercise. For the
intended deployment, confirm that external delivery is authorized. Then run:

```sh
docker compose run --rm tool reference:check
docker compose up -d --wait web worker scheduler
```

Verify the account and request state, audit history, attachment bytes,
notification intent state, and readiness. Keep the original data until the
restored set is verified. The worker and scheduler reconcile eligible durable
state as they resume. The application does not provide automatic disaster
recovery or exactly-once external delivery across
restoration.

## 8. Troubleshooting

| Observation | Check and response |
| --- | --- |
| Container exits before startup | Inspect the safe diagnostic and the settings required by that service. Verify its own database URL rather than supplying a more privileged login. |
| Readiness fails | Inspect configuration, database access, applied migrations, account invariants, and private storage. |
| Sign-in fails or is rate-limited | Check the intended account and mode, session and cache access, and ingress forwarding boundary. Do not disable authentication protections. |
| Business operation reports a conflict | Reload the current record and inspect its state and revision. Do not replay stale mutations. |
| Notification stays pending | Inspect scheduler and worker progress, reservation time, due time, and failure category. |
| SMTP is unavailable | Check connectivity, TLS mode, certificate trust, sender, and credentials. Preserve TLS verification and let the retry policy handle temporary failures. |
| Notification is failed | Correct the failure cause and use the explicit retry command for the identified intent if delivery is still needed. |
| Attachment download fails | Check authorization, metadata association, private storage availability, and the matching backup set. |
| Cleanup is deferred | Correct the storage access problem and allow the next cleanup run to retry. |
| Migration fails | Check the separate migration login, schema ownership, and database state. Preserve existing data and inspect the failure before proceeding. |

## 9. Local demo mode

The demo uses the separate `reference-demo` project, fixed sample accounts,
local generated secrets, and captured mail. Use the commands in
[`GETTING_STARTED.md`](GETTING_STARTED.md) to start, inspect, stop, and reset
it. Stop and restart retain its four volumes. Reset deliberately removes
those volumes and is intended only for a disposable demo.

For an explicit command against a running demo, select its Compose definition:

```sh
docker compose --project-name reference-demo --file compose.demo.yaml run --rm --no-deps tool reference:check
docker compose --project-name reference-demo --file compose.demo.yaml run --rm --no-deps tool reference:notification-status
./scripts/demo.sh deliveries
```

Do not run deployment account creation, bootstrap role preparation, or
external SMTP procedures against the demo. A captured message is a local
record, not a message delivered to a real mailbox.
