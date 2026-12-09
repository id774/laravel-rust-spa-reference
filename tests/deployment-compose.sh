#!/bin/sh
# deployment-compose.sh: Exercise the deployment composition and database roles.
#
# Description:
# Runs migrations, account provisioning, and an HTTP workflow using isolated
# Compose services and restricted database credentials. Tests denied database
# operations and verifies that repeated migrations preserve application state.
#
# Test:
# ./tests/deployment-compose.sh
#
# Requirements:
# Docker Engine, Docker Compose, curl, OpenSSL, and the built application image
# or access to the package and image registries.
#
# Author: id774 (More info: https://id774.net)
# Source Code: https://github.com/id774/laravel-rust-spa-reference
# License: The GPL version 3, or LGPL version 3 (Dual License).
# Contact: idnanashi@gmail.com
#
# Version History:
# v1.0 2026-12-09
#      Initial release.

set -eu
cd "$(dirname "$0")/.."
umask 077
scratch=$(mktemp -d)
project=reference-deployment-$(openssl rand -hex 8)
env_file=$scratch/deployment.env
deployment_env=$env_file
override=$scratch/isolation.yaml
admin_password=$(openssl rand -hex 16)
migration_password=$(openssl rand -hex 16)
runtime_password=$(openssl rand -hex 16)
account_password="Test1!$(openssl rand -hex 16)"

# Compose gives inherited environment variables precedence over its env file.
unset APP_URL APP_KEY REFERENCE_WEB_BIND REFERENCE_TRUSTED_PROXIES \
    POSTGRES_USER POSTGRES_PASSWORD POSTGRES_DB DATABASE_URL \
    REFERENCE_MIGRATION_DATABASE_URL MAIL_FROM_ADDRESS MAIL_FROM_NAME \
    REFERENCE_SMTP_HOST REFERENCE_SMTP_PORT REFERENCE_SMTP_TLS \
    REFERENCE_SMTP_USERNAME REFERENCE_SMTP_PASSWORD LOG_LEVEL

cat > "$env_file" <<EOF
APP_URL=https://reference.example.test
APP_KEY=base64:$(openssl rand -base64 32)
REFERENCE_WEB_BIND=127.0.0.1
REFERENCE_TRUSTED_PROXIES=127.0.0.1
POSTGRES_USER=reference_admin
POSTGRES_PASSWORD=$admin_password
POSTGRES_DB=reference
DATABASE_URL=postgres://reference_runtime:$runtime_password@postgres:5432/reference
REFERENCE_MIGRATION_DATABASE_URL=postgres://reference_migrator:$migration_password@postgres:5432/reference
MAIL_FROM_ADDRESS=sender@example.test
MAIL_FROM_NAME=Reference Deployment Test
REFERENCE_SMTP_HOST=127.0.0.1
REFERENCE_SMTP_PORT=1
REFERENCE_SMTP_TLS=starttls
LOG_LEVEL=info
EOF
cat > "$override" <<'YAML'
services:
  web:
    ports: !override
      - '127.0.0.1::8000'
  postgres:
    command: ['postgres', '-c', 'log_connections=on']
YAML

dc() {
    docker compose --project-name "$project" --env-file "$deployment_env" \
        --file compose.yaml --file "$override" "$@"
}

cleanup() {
    result=$?
    trap - EXIT
    if ! dc --profile tools down --volumes --remove-orphans; then
        result=1
    fi
    rm -rf "$scratch"
    exit "$result"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

same() {
    if [ "$1" != "$2" ]; then
        printf '%s: expected %s, observed %s\n' "$3" "$1" "$2" >&2
        exit 1
    fi
}

admin() {
    dc exec -T postgres psql -XAt -v ON_ERROR_STOP=1 -U reference_admin -d reference "$@"
}

runtime() {
    dc exec -T -e "PGPASSWORD=$runtime_password" postgres \
        psql -XAt -v ON_ERROR_STOP=1 -h 127.0.0.1 -U reference_runtime -d reference "$@"
}

deny() {
    if runtime > "$scratch/rejection" 2>&1 <<SQL
\set VERBOSITY verbose
BEGIN;
$1
ROLLBACK;
SQL
    then
        printf 'Unexpected privilege: %s\n' "$1" >&2
        exit 1
    fi
    grep -q 'ERROR: *42501:' "$scratch/rejection"
}

container_ip() {
    docker inspect --format '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' \
        "$(dc ps -q "$1")"
}

check_process_connection() {
    address=$(container_ip "$1")
    tries=0
    until [ "$(admin -c "SELECT count(*) > 0 AND bool_and(usename = 'reference_runtime')
        FROM pg_stat_activity WHERE client_addr = '$address'::inet")" = t ]; do
        tries=$((tries + 1))
        [ "$tries" -lt 30 ] || { printf '%s has no runtime database session\n' "$1" >&2; exit 1; }
        sleep 1
    done
}

postgres_connections() {
    dc logs --no-color postgres > "$scratch/postgres.log" &&
        awk -v pattern="$1" '$0 ~ pattern { count++ }
            END { print count + 0 }' "$scratch/postgres.log"
}

require_role_connection() {
    if [ "$(postgres_connections "connection authorized: user=$1 database=reference")" -le "$2" ]; then
        printf '%s did not connect as %s\n' "$3" "$1" >&2
        exit 1
    fi
}

migrate() {
    before=$(postgres_connections 'connection authorized: user=reference_migrator database=reference')
    deployment_env=$migration_only dc run --rm -T migrate
    require_role_connection reference_migrator "$before" migrate
}

tool() {
    before=$(postgres_connections 'connection authorized: user=reference_runtime database=reference')
    dc run --rm -T tool "$@"
    require_role_connection reference_runtime "$before" "$1"
}

snapshot() {
    for table in users requests attachments file_objects audit_records notification_intents; do
        admin -c "SELECT md5(coalesce(jsonb_agg(to_jsonb(t) ORDER BY to_jsonb(t))::text, '')) FROM $table t"
    done
}

reject_missing_url() {
    case_env=$1
    service=$2
    # PostgreSQL logs TCP peers with a port, unlike its socket health checks.
    before=$(postgres_connections 'connection received: host=.* port=')
    result=0
    deployment_env=$case_env dc --progress quiet run --rm --no-deps -T "$service" \
        > "$scratch/refusal.out" 2> "$scratch/refusal.err" || result=$?
    same 1 "$result" "$service with ${case_env##*/} exit code"
    # Compose may append a blank line. Compare all nonempty output without
    # printing unexpected container output.
    sed '/^$/d' "$scratch/refusal.err" > "$scratch/refusal-message"
    if [ -s "$scratch/refusal.out" ] || ! cmp -s "$scratch/expected-refusal" "$scratch/refusal-message"; then
        printf '%s with %s did not emit the required diagnostic\n' "$service" "${case_env##*/}" >&2
        exit 1
    fi
    same "$before" "$(postgres_connections 'connection received: host=.* port=')" \
        "$service with ${case_env##*/} TCP connections"
    printf '%s with %s: exit 1, safe diagnostic, no database connection.\n' "$service" "${case_env##*/}"
}

docker compose --file compose.demo.yaml config --quiet
docker compose --env-file "$env_file" --file compose.yaml config --quiet
dc up -d --wait postgres
gateway=$(docker inspect --format '{{range .NetworkSettings.Networks}}{{.Gateway}}{{end}}' \
    "$(dc ps -q postgres)")
# Host loopback is the test ingress. Docker supplies its bridge gateway peer.
sed "s/^REFERENCE_TRUSTED_PROXIES=.*/REFERENCE_TRUSTED_PROXIES=$gateway/" \
    "$env_file" > "$scratch/ingress.env"
mv "$scratch/ingress.env" "$env_file"
runtime_only=$scratch/migration-url-omitted.env
migration_only=$scratch/runtime-url-omitted.env
runtime_empty=$scratch/runtime-url-empty.env
migration_empty=$scratch/migration-url-empty.env
sed '/^REFERENCE_MIGRATION_DATABASE_URL=/d' "$env_file" > "$runtime_only"
sed '/^DATABASE_URL=/d' "$env_file" > "$migration_only"
sed 's/^DATABASE_URL=.*/DATABASE_URL=/' "$env_file" > "$runtime_empty"
sed 's/^REFERENCE_MIGRATION_DATABASE_URL=.*/REFERENCE_MIGRATION_DATABASE_URL=/' \
    "$env_file" > "$migration_empty"
deployment_env=$runtime_only dc config --quiet
deployment_env=$migration_only dc config --quiet
printf '%s\n' 'Compose configuration passed with either connection URL omitted.'
same 'reference_admin|t' "$(admin -c "SELECT current_user, rolsuper
    FROM pg_roles WHERE rolname = current_user")" "bootstrap identity"
admin < database/deployment/prepare.sql
admin -v "migrator_password=$migration_password" -v "runtime_password=$runtime_password" <<'SQL'
SELECT format('ALTER ROLE reference_migrator PASSWORD %L', :'migrator_password') \gexec
SELECT format('ALTER ROLE reference_runtime PASSWORD %L', :'runtime_password') \gexec
SQL
migrate
same 9 "$(admin -c 'SELECT count(*) FROM migrations')" "migrations applied"
admin < database/deployment/grants.sql
printf '%s\n' 'Applied nine migrations as reference_migrator with the runtime URL omitted.'

printf '%s\n' 'DATABASE_URL is required in deployment mode.' > "$scratch/expected-refusal"
# Confirm the PostgreSQL log records TCP connections before testing their absence.
[ "$(postgres_connections 'connection received: host=.* port=')" -gt 0 ]
snapshot > "$scratch/before-refusals"
for service in web worker scheduler tool; do
    reject_missing_url "$migration_only" "$service"
    reject_missing_url "$runtime_empty" "$service"
done
reject_missing_url "$runtime_only" migrate
reject_missing_url "$migration_empty" migrate
snapshot > "$scratch/after-refusals"
cmp "$scratch/before-refusals" "$scratch/after-refusals"

deployment_env=$runtime_only
same reference_runtime "$(runtime -c 'SELECT current_user')" "runtime identity"

same t "$(admin -c "
    SELECT count(*) = 2 AND bool_and(rolcanlogin AND NOT (
        rolsuper OR rolcreatedb OR rolcreaterole OR rolreplication OR rolbypassrls OR rolinherit))
    FROM pg_roles WHERE rolname IN ('reference_migrator', 'reference_runtime')")" "role attributes"
same t "$(runtime -c "
    SELECT current_user = 'reference_runtime'
        AND has_database_privilege(current_database(), 'CONNECT')
        AND has_schema_privilege('public', 'USAGE')
        AND NOT has_schema_privilege('public', 'CREATE')
        AND NOT has_database_privilege(current_database(), 'CREATE,TEMP')
        AND NOT pg_has_role('reference_migrator', 'MEMBER')
        AND NOT pg_has_role('reference_admin', 'MEMBER')
        AND NOT EXISTS (SELECT FROM pg_auth_members WHERE member = current_user::regrole)
        AND (SELECT pg_get_userbyid(datdba) = 'reference_admin'
             FROM pg_database WHERE datname = current_database())
        AND (SELECT pg_get_userbyid(nspowner) = 'reference_migrator'
             FROM pg_namespace WHERE nspname = 'public')
        AND NOT EXISTS (SELECT FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
                        WHERE n.nspname = 'public' AND pg_get_userbyid(c.relowner) <> 'reference_migrator')
        AND NOT has_table_privilege('requests', 'TRUNCATE')
        AND NOT has_table_privilege('audit_records', 'UPDATE,DELETE')
        AND NOT has_table_privilege('migrations', 'INSERT,UPDATE,DELETE')
        AND NOT EXISTS (
            SELECT FROM information_schema.table_privileges
            WHERE grantee = current_user AND is_grantable = 'YES')
        AND NOT EXISTS (
            SELECT FROM information_schema.column_privileges
            WHERE grantee = current_user AND is_grantable = 'YES')")" "restricted runtime privileges"

for role in REQUESTER APPROVER ADMINISTRATOR; do
    short_role=$(printf '%s' "$role" | tr '[:upper:]' '[:lower:]')
    printf '%s\n' "$account_password" | tool reference:create-user \
        --email "$short_role@deployment.example.test" --name "$role" --role "$role"
done
same 3 "$(admin -c 'SELECT count(*) FROM users WHERE NOT is_demo')" "provisioned accounts"
tool reference:check
dc up -d --wait web worker scheduler
same '' "$(dc --profile tools ps --all --quiet migrate)" "migration container during runtime startup"
for service in web worker scheduler; do
    check_process_connection "$service"
done
port=$(dc port web 8000)
base_url=http://localhost:${port##*:}

http() {
    expected=$1
    path=$2
    shift 2
    code=$(curl -4 --silent --show-error --max-time 10 \
        --header 'Host: reference.example.test' --header 'X-Forwarded-Proto: https' \
        --output "$scratch/response" --dump-header "$scratch/headers" \
        --write-out '%{http_code}' "$@" "$base_url$path")
    same "$expected" "$code" "$path HTTP response"
}

tries=0
until curl -4 --silent --fail --max-time 2 -H 'Host: reference.example.test' "$base_url/up" >/dev/null; do
    tries=$((tries + 1))
    [ "$tries" -lt 30 ] || exit 1
    sleep 1
done
http 200 /up
same '{"status":"ok"}' "$(cat "$scratch/response")" "readiness"
printf '%s\n' 'Runtime tool, web, worker, and scheduler connected with the migration URL omitted.'
dc stop scheduler worker

use_account() {
    cookies=$scratch/$1.cookies
    [ -f "$cookies" ] || : > "$cookies"
}

visit() {
    # The ingress origin is HTTPS. The HTTP backend is reached over loopback,
    # so forward the Secure cookies explicitly as the browser would via TLS.
    cookie_header=$(paste -sd ';' "$cookies")
    http "$@" --header "Cookie: $cookie_header"
    awk '
        FILENAME == ARGV[1] {
            name = $0
            sub(/=.*/, "", name)
            pairs[name] = $0
            next
        }
        tolower($0) ~ /^set-cookie: / {
            sub(/^[^:]+: /, "")
            sub(/[;\r].*/, "")
            name = $0
            sub(/=.*/, "", name)
            pairs[name] = $0
        }
        END { for (name in pairs) print pairs[name] }
    ' "$cookies" "$scratch/headers" > "$scratch/cookies.next"
    mv "$scratch/cookies.next" "$cookies"
}

mutate() {
    token=$(sed -n 's/^XSRF-TOKEN=//p' "$cookies" | sed 's/%3D/=/g; s/%2B/+/g; s|%2F|/|g')
    [ -n "$token" ] || { printf 'Missing CSRF token for %s\n' "$1" >&2; exit 1; }
    visit 303 "$@" --header "X-XSRF-TOKEN: $token"
}

login() {
    use_account "$1"
    visit 200 /login
    mutate /login --data-urlencode "email=$1@deployment.example.test" \
        --data-urlencode "password=$account_password"
    visit 200 /requests
}

use_account requester
visit 200 /login
mutate /login --data-urlencode email=requester@deployment.example.test \
    --data-urlencode password=invalid-validation-password
same 1 "$(admin -c "SELECT count(*) FROM cache WHERE key LIKE '%rate_limit:%'")" "failed sign-in cache"
login requester
same 0 "$(admin -c "SELECT count(*) FROM cache WHERE key LIKE '%rate_limit:%'")" "cleared sign-in cache"
same 1 "$(admin -c 'SELECT count(*) FROM sessions WHERE user_id IS NOT NULL')" "authenticated session"
mutate /requests --data-urlencode 'title=Deployment test' --data-urlencode 'description=Original'
request_id=$(admin -c 'SELECT id FROM requests')
[ -n "$request_id" ]
request=/requests/$request_id
mutate "$request" -X PATCH --data-urlencode revision=1 \
    --data-urlencode 'title=Deployment edited' --data-urlencode 'description=Updated'
same 'DRAFT|2|Deployment edited' \
    "$(admin -c "SELECT status, revision, title FROM requests WHERE id = $request_id")" "edited draft"

printf '%%PDF-1.7\n1 0 obj\n<< >>\nendobj\ntrailer\n<< >>\n%%%%EOF\n' > "$scratch/sample.pdf"
mutate "$request/attachments" -F revision=2 -F "file=@$scratch/sample.pdf;type=application/pdf"
attachment_id=$(admin -c 'SELECT id FROM attachments')
visit 200 "$request/attachments/$attachment_id"
cmp "$scratch/sample.pdf" "$scratch/response"
mutate "$request/attachments/$attachment_id" -X DELETE --data-urlencode revision=3
visit 404 "$request/attachments/$attachment_id"
dc run --rm -T tool reference:cleanup-attachments
same 0 "$(admin -c 'SELECT count(*) FROM file_objects')" "removed file registry"
mutate "$request/attachments" -F revision=4 -F "file=@$scratch/sample.pdf;type=application/pdf"
retained_attachment=$(admin -c 'SELECT id FROM attachments')
mutate "$request/submit" --data-urlencode revision=5
login approver
mutate "$request/approve" --data-urlencode revision=6
login administrator
visit 200 /admin/audit
same 'APPROVED|7' "$(admin -c "SELECT status, revision FROM requests WHERE id = $request_id")" "approval"
same 7 "$(admin -c "SELECT count(*) FROM audit_records WHERE request_id = $request_id")" "audit inserts"
same 2 "$(admin -c "SELECT count(*) FROM notification_intents WHERE status = 'PENDING' AND attempt_count = 0")" "durable intents"

snapshot > "$scratch/before-denials"
deny 'SET ROLE reference_admin;'
deny 'SET ROLE reference_migrator;'
deny 'CREATE ROLE validation_denied;'
deny 'CREATE SCHEMA validation_denied;'
deny 'CREATE TABLE public.validation_denied (id bigint);'
deny 'CREATE TEMP TABLE validation_denied (id bigint);'
deny 'TRUNCATE requests;'
deny 'UPDATE audit_records SET revision = revision;'
deny 'DELETE FROM audit_records;'
deny 'INSERT INTO migrations SELECT * FROM migrations WHERE false;'
deny 'UPDATE migrations SET migration = migration;'
deny 'DELETE FROM migrations;'
deny 'ALTER TABLE requests ADD COLUMN validation_denied bigint;'
snapshot > "$scratch/after-denials"
cmp "$scratch/before-denials" "$scratch/after-denials"

dc run --rm -T tool reference:recover-notifications
same 2 "$(admin -c 'SELECT count(*) FROM jobs')" "database jobs dispatched"
# No SMTP server listens inside the worker at the configured loopback address.
# The native worker must finish each job and leave a retryable intent.
dc up -d --wait worker
tries=0
until [ "$(admin -c "SELECT count(*) FROM notification_intents
    WHERE status = 'PENDING' AND attempt_count = 1 AND last_error_code = 'TRANSPORT_UNAVAILABLE'
      AND next_attempt_at > now() AND claim_token IS NULL")" = 2 ]; do
    tries=$((tries + 1))
    [ "$tries" -lt 45 ] || exit 1
    sleep 1
done
dc stop worker
same 0 "$(admin -c 'SELECT count(*) FROM jobs')" "queue completed"
same 0 "$(admin -c 'SELECT count(*) FROM failed_jobs')" "no native job failures"

snapshot > "$scratch/before-migration"
migrate > "$scratch/migrate.log" 2>&1
grep -F 'No pending migrations' "$scratch/migrate.log"
admin < database/deployment/grants.sql
dc stop web
dc up -d --wait web worker scheduler
port=$(dc port web 8000)
base_url=http://localhost:${port##*:}
check_process_connection web
use_account requester
visit 200 "$request/attachments/$retained_attachment"
cmp "$scratch/sample.pdf" "$scratch/response"
snapshot > "$scratch/after-migration"
cmp "$scratch/before-migration" "$scratch/after-migration"
printf '%s\n' 'Deployment role, workflow, retry, and persistence checks passed.'
