# The server for shared maps, without a shell and without root. See
# crates/cybermind-server/README.md. Built from the root of the repository:
#   docker build -f packaging/server/Dockerfile -t cybermind-server .
FROM rust:1.100-slim-bookworm@sha256:47145dcd375f5f2a29b245a79009b5a341c6001cf42e9bff5f5e5ab9f4abf16a AS build
WORKDIR /source
COPY . .
# These two directories only save time. The program is copied out of them.
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/target \
    CARGO_TARGET_DIR=/target cargo build --release --locked -p cybermind-server \
    && cp /target/release/cybermind-server /cybermind-server

FROM gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f
COPY --from=build /cybermind-server /cybermind-server
COPY LICENSE /LICENSE
ENV CYBERMIND_LISTEN=0.0.0.0:8080
EXPOSE 8080
USER nonroot
HEALTHCHECK --interval=15s --timeout=5s --start-period=20s CMD ["/cybermind-server", "health"]
ENTRYPOINT ["/cybermind-server"]
