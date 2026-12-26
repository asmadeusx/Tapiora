# Multi-stage build: rust -> debian:bookworm-slim
FROM rust:1.90-bookworm AS builder

WORKDIR /app

COPY backend ./backend
COPY migrations ./migrations

RUN cd backend && cargo build --release

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --uid 10001 tapiora

WORKDIR /app

COPY --from=builder /app/backend/target/release/tapiora-backend /usr/local/bin/tapiora-backend

USER tapiora

ENV BIND_ADDR=0.0.0.0:8080 \
    LOG_FORMAT=json \
    RUST_LOG=info,sqlx=warn

EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=5s --start-period=15s --retries=3 \
    CMD curl -fsS http://localhost:8080/healthz || exit 1

ENTRYPOINT ["/usr/local/bin/tapiora-backend"]
