# syntax=docker/dockerfile:1
# Backend image. Build context: the repository root.

# Keep in sync with backend/rust-toolchain.toml (spec A1).
ARG RUST_VERSION=1.100.0

FROM rust:${RUST_VERSION}-bookworm AS builder
ARG RUST_VERSION
# Use the image's toolchain as is: the toolchain file's rustfmt/clippy
# components are only needed by the gates, not to build the binary.
ENV RUSTUP_TOOLCHAIN=${RUST_VERSION}
WORKDIR /src
COPY backend/ ./
# Cargo judges freshness by mtime and the target cache is shared across
# checkouts: stamp the sources with the build time so a stale artifact from
# another branch or worktree is never reused.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    find crates migrations seeds -type f -exec touch {} + \
    && cargo build --release --locked -p app \
    && cp target/release/catraca-api /catraca-api

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl tzdata \
    && rm -rf /var/lib/apt/lists/*
RUN useradd --system --uid 10001 --no-create-home --shell /usr/sbin/nologin catraca
ENV TZ=America/Sao_Paulo \
    PATH=/app:$PATH \
    PORT=8080 \
    SEEDS_DIR=/app/seeds \
    RUST_LOG=info
WORKDIR /app
COPY --from=builder /catraca-api /app/catraca-api
COPY backend/seeds/ /app/seeds/
USER catraca
EXPOSE 8080
ENTRYPOINT ["/app/catraca-api"]
CMD ["serve"]
