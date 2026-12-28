# syntax=docker/dockerfile:1

# Build from the repository root:
#   docker build -f lecturo-relay/Dockerfile -t lecturo-relay .

# --- Build the release binary ------------------------------------------------
FROM rust:1.100.1-slim-bookworm AS build
WORKDIR /src
# ring (used by rustls) compiles C; the slim Rust image needs a C toolchain.
RUN apt-get update \
    && apt-get install -y --no-install-recommends build-essential \
    && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY rust-toolchain.toml ./
COPY crates/lecturo-domain crates/lecturo-domain
COPY lecturo-relay lecturo-relay
# The root workspace resolves every member manifest, so the desktop crate's
# manifest and targets must be present even though only the relay is built.
COPY lecturo-desktop/Cargo.toml lecturo-desktop/Cargo.toml
COPY lecturo-desktop/src lecturo-desktop/src
RUN cargo build --release -p lecturo-relay

# --- Runtime -----------------------------------------------------------------
FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home lecturo \
    && mkdir -p /data \
    && chown lecturo:lecturo /data
WORKDIR /app
COPY --from=build /src/target/release/lecturo-relay /usr/local/bin/lecturo-relay
ENV RELAY_PORT=8787 \
    QUOTA_FILE=/data/relay-quota.json
EXPOSE 8787
USER lecturo
ENTRYPOINT ["/usr/local/bin/lecturo-relay"]
