# syntax=docker/dockerfile:1
# Dockerfile: Container image of the reference application.
#
# Description:
# Builds the Inertia frontend assets from the npm lockfile and the release
# binary from the Cargo lockfile with the pinned toolchain image. It then
# copies the binary, assets, templates, and the build image's trusted CA
# certificate bundle into a slim runtime image. The same image runs the web,
# worker, scheduler, and one-shot operations as a non-root account. The web
# role listens on port 8000.
#
# Build / Run:
# docker build -t laravel-rust-spa-reference:local .
# The Compose files compose.demo.yaml and compose.yaml run the image.
#
# Requirements:
# Docker Engine with BuildKit, and network access to the image and package
# registries during the build.
#
# Author: id774 (More info: https://id774.net)
# Source Code: https://github.com/id774/laravel-rust-spa-reference
# License: The GPL version 3, or LGPL version 3 (Dual License).
# Contact: idnanashi@gmail.com
#
# Version History:
# v1.0 2026-12-09
#      Initial release.

FROM node:24.23.0-trixie-slim@sha256:83079001d4ca6bf276035aa1c7b819b9542fc87a858a4fdc52ccc014bbf92143 AS assets
WORKDIR /src
COPY package.json package-lock.json ./
RUN npm ci
COPY tsconfig.json vite.config.ts ./
COPY resources ./resources
RUN npm run build

FROM rust:1.99.0-slim-trixie@sha256:2752b332db73fdbb7dc576f06c82ed1f312005784ef913d7e04a28f5f55dc581 AS binary
WORKDIR /src
COPY Cargo.toml Cargo.lock build.rs ./
COPY src ./src
COPY database ./database
RUN cargo build --locked --release

FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0 AS runtime
COPY --from=binary /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
RUN useradd --system --uid 10001 --user-group --home-dir /app --shell /usr/sbin/nologin reference \
    && install -d -o reference -g reference -m 0700 \
        /var/lib/reference/private /var/lib/reference/capture \
    && install -d -o reference -g reference -m 0755 /var/lib/reference/secrets
WORKDIR /app
COPY --from=binary /src/target/release/laravel-rust-spa-reference /usr/local/bin/laravel-rust-spa-reference
COPY --from=assets /src/public/build ./public/build
COPY resources/views ./resources/views
COPY scripts/container-entrypoint.sh /usr/local/bin/container-entrypoint
USER reference
ENV APP_BASE_PATH=/app \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000
EXPOSE 8000
ENTRYPOINT ["/usr/local/bin/container-entrypoint"]
