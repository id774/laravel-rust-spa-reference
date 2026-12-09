#!/bin/sh
# container-entrypoint.sh: Start the application binary in the container.
#
# Description:
# Reads the application key and the database URL from the files named by
# APP_KEY_FILE and DATABASE_URL_FILE when they are set, so that secrets can
# come from a private volume instead of the container environment. It
# checks the database URL in deployment mode, and then replaces itself with
# the application binary and the given arguments. Without arguments, the
# binary runs the web role.
#
# Usage:
# container-entrypoint [COMMAND [ARGUMENTS...]]
#
# Requirements:
# The laravel-rust-spa-reference binary in PATH.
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

if [ -n "${APP_KEY_FILE:-}" ]; then
    APP_KEY=$(cat "$APP_KEY_FILE")
    export APP_KEY
fi
if [ -n "${DATABASE_URL_FILE:-}" ]; then
    DATABASE_URL=$(cat "$DATABASE_URL_FILE")
    export DATABASE_URL
fi
unset APP_KEY_FILE DATABASE_URL_FILE

if [ "${APP_MODE-deployment}" = deployment ] && [ -z "${DATABASE_URL:-}" ]; then
    printf '%s\n' 'DATABASE_URL is required in deployment mode.' >&2
    exit 1
fi

exec laravel-rust-spa-reference "$@"
