# syntax=docker/dockerfile:1
# Gates runner: Rust toolchain + Node 22 + shellcheck. The working tree is
# bind-mounted at /workspace by compose.yaml (profile `gates`).

ARG RUST_VERSION=1.100.0

FROM node:22-bookworm-slim AS node

FROM rust:${RUST_VERSION}-bookworm
ARG RUST_VERSION
RUN rustup component add --toolchain ${RUST_VERSION} rustfmt clippy
RUN apt-get update \
    && apt-get install -y --no-install-recommends shellcheck \
    && rm -rf /var/lib/apt/lists/*
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
    && ln -s ../lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx \
    && node --version && npm --version && shellcheck --version | head -2
ENV TZ=America/Sao_Paulo
WORKDIR /workspace
CMD ["bash", "scripts/gates-inner.sh"]
