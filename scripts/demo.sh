#!/bin/sh
# demo.sh: Start, inspect, stop, or reset the local demonstration.
#
# Description:
# Manages the reference-demo Compose project defined in compose.demo.yaml.
# Starting builds the image from the committed definitions, creates or reuses
# the dedicated demo volumes and the locally generated application key and
# database password, starts PostgreSQL and waits until it is ready, runs the
# migrations and the demo account provisioning, validates the configuration,
# and starts the web, worker, and scheduler roles. It succeeds only after
# those roles are running and the web health check passes. Other commands
# show the status of the containers and notifications, list captured messages,
# stop the demonstration without deleting data, or remove the demo volumes.
#
# Usage:
# ./scripts/demo.sh [start]
# ./scripts/demo.sh status
# ./scripts/demo.sh deliveries [--intent ID]
# ./scripts/demo.sh stop
# ./scripts/demo.sh reset
#
# Requirements:
# Docker Engine with Docker Compose v2, curl, and network access for the
# initial image and dependency downloads.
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

URL=http://127.0.0.1:8000
ROLES="web worker scheduler"

compose() {
    docker compose --project-name reference-demo --file compose.demo.yaml "$@"
}

fail() {
    echo "demo.sh: $*" >&2
    exit 1
}

require_tools() {
    command -v docker >/dev/null 2>&1 || fail "Docker Engine is required."
    docker compose version >/dev/null 2>&1 || fail "Docker Compose v2 is required."
}

tool() {
    compose run --rm --no-deps tool "$@"
}

running_roles() {
    compose ps --status running --services
}

start() {
    command -v curl >/dev/null 2>&1 || fail "curl is required."

    echo "Building the application image..."
    compose build tool

    echo "Preparing the demo volumes and local secrets..."
    compose run --rm --no-deps secrets

    echo "Starting PostgreSQL..."
    compose up --detach --wait postgres

    echo "Running migrations and demo provisioning..."
    tool migrate --force
    tool reference:seed-demo
    tool reference:check

    echo "Starting the web, worker, and scheduler roles..."
    compose up --detach $ROLES

    attempts=0
    until curl --silent --fail --output /dev/null "$URL/up"; do
        attempts=$((attempts + 1))
        if [ "$attempts" -ge 60 ]; then
            compose ps >&2
            fail "The web health check did not succeed."
        fi
        sleep 1
    done

    running=$(running_roles)
    for role in $ROLES; do
        echo "$running" | grep -qx "$role" || fail "The $role role is not running."
    done

    cat <<EOF

The local demonstration is running at $URL

Role           Email
Requester      requester@example.test
Approver       approver@example.test
Administrator  administrator@example.test

The password for these local demonstration accounts is ReferenceDemo123!
EOF
}

status() {
    compose ps
    running=$(running_roles)
    if echo "$running" | grep -qx postgres; then
        echo
        tool reference:notification-status
    fi
}

deliveries() {
    tool reference:demo-deliveries "$@"
}

stop() {
    compose down
}

reset() {
    compose --profile setup --profile tools down --volumes --remove-orphans
    echo "The demo database, file, mail capture, and secret volumes were removed."
}

require_tools

command=${1:-start}
if [ "$#" -gt 0 ]; then
    shift
fi

case "$command" in
    start) start ;;
    status) status ;;
    deliveries) deliveries "$@" ;;
    stop) stop ;;
    reset) reset ;;
    *) fail "Unknown command '$command'. Use start, status, deliveries, stop, or reset." ;;
esac
