FROM rust:1.98-slim-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && touch src/main.rs && cargo fetch --locked
COPY migrations migrations
COPY web web
COPY src src
RUN --mount=type=cache,target=/app/target cargo build --locked --release && cp target/release/mikrotik-stats /netpulse

FROM debian:bookworm-slim
ARG APP_UID=1000
RUN mkdir -p /data /run/certs && chown ${APP_UID} /data
COPY --from=build /netpulse /usr/local/bin/netpulse
USER ${APP_UID}:65534
ENTRYPOINT ["/usr/local/bin/netpulse"]
