# ── build ──────────────────────────────────────────────────────────────────
FROM rust:1.89-slim AS builder
WORKDIR /app

# Cache dependencies: build a dummy target first, then the real sources.
COPY Cargo.toml ./
COPY Cargo.lock* ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && \
    cargo build --release && rm -rf src

COPY src ./src
COPY migrations ./migrations
# Touch main so cargo rebuilds it (the dummy has the same path).
RUN touch src/main.rs && cargo build --release

# ── runtime ────────────────────────────────────────────────────────────────
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app

COPY --from=builder /app/target/release/reaper-api /usr/local/bin/reaper-api
COPY migrations ./migrations

ENV UPLOAD_DIR=/data/uploads
RUN mkdir -p /data/uploads
EXPOSE 8012

CMD ["reaper-api"]
