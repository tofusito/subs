FROM node:24-alpine AS web
WORKDIR /web
COPY web/package*.json ./
RUN npm ci --no-audit --no-fund
COPY web ./
RUN npm run build

FROM rust:1-alpine AS src
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.* ./
RUN mkdir src && touch src/lib.rs && echo 'fn main(){}' > src/main.rs

# Tests and app compile in parallel, with dependencies in their own layer so a code change does not rebuild them.
# No passing tests, no image: the final stage copies their marker.
# Each version deletes its own target, so the build cache does not grow by gigabytes per version.
FROM src AS checks
# No debug symbols or incremental files: they only fill the build cache.
ENV CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
RUN cargo test --locked --no-run
COPY src src
COPY tests tests
RUN touch src/lib.rs src/main.rs && cargo test --locked && touch /ok && rm -rf target

FROM src AS app
RUN cargo build --release --locked
COPY src src
RUN touch src/lib.rs src/main.rs && cargo build --release --locked && mv target/release/subs /subs && rm -rf target

FROM alpine:3.23
RUN adduser -D -u 1000 subs && mkdir /data && chown subs /data
COPY --from=app /subs /app/subs
COPY --from=checks /ok /app/tests-ok
COPY --from=web /web/dist /app/web
USER subs
VOLUME /data
EXPOSE 8080
CMD ["/app/subs"]
