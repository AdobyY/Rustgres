# syntax=docker/dockerfile:1
FROM rust:1.100-alpine AS dev
RUN apk add --no-cache musl-dev && rustup component add clippy rustfmt
WORKDIR /src

FROM --platform=$BUILDPLATFORM node:26-alpine AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY web ./
RUN npm run build

FROM dev AS server
COPY Cargo.toml Cargo.lock ./
COPY server server
COPY --from=web /src/web/dist web/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked && cp target/release/rustgres /rustgres && mkdir /empty

FROM scratch
COPY --from=server /rustgres /rustgres
COPY --from=server --chown=10001:10001 /empty /data
USER 10001:10001
VOLUME /data
EXPOSE 8432
HEALTHCHECK --interval=10s --timeout=3s --start-period=5s --start-interval=200ms CMD ["/rustgres", "healthcheck"]
ENTRYPOINT ["/rustgres"]
