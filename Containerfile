# All build args — defined once at the top.
# CI overrides BUILDER_PREFIX/BUILDER_TAG to pull cached builder from registry.
ARG BUILD_IMAGE=quay.io/almalinuxorg/almalinux:10.1-20260129
ARG RUNTIME_IMAGE=quay.io/almalinuxorg/10-micro:10.1-20260129
ARG BUILDER_PREFIX=
ARG BUILDER_TAG=

# ---- Devcontainer ----
FROM ${BUILD_IMAGE} AS dev

RUN dnf install -y gcc make curl ca-certificates git && dnf clean all

COPY rust-toolchain.toml /tmp/rust-toolchain.toml
RUN RUST_VERSION=$(grep 'channel' /tmp/rust-toolchain.toml | awk -F'"' '{print $2}') \
    && curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain ${RUST_VERSION} \
    && rm -f /tmp/rust-toolchain.toml

ENV PATH="/root/.cargo/bin:${PATH}"

RUN rustup component add rustfmt clippy \
    && cargo install cargo-audit --version 0.22.1 --locked \
    && cargo install cargo-deny --version 0.19.4 --locked \
    && cargo install cargo-about --version 0.9.0 --locked --features cli

ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH="/usr/local/cargo/bin:${PATH}"

RUN mv /root/.rustup /usr/local/rustup \
    && mv /root/.cargo /usr/local/cargo \
    && chmod -R a+rwX /usr/local/rustup /usr/local/cargo

# ---- Builder ----
FROM dev AS builder
WORKDIR /build

COPY . .
# Build artifacts only. Do not run tests/checks here by default.
RUN cargo build --locked --workspace --release \
    && cargo doc --locked --workspace --no-deps --document-private-items \
    && cargo about generate --config .cargo/about.toml .cargo/about.hbs > THIRD_PARTY_LICENSES.html

# ---- Builder Cache ----
# Allows CI to substitute a pre-built builder image from the registry,
# avoiding a full rebuild in the runtime stage.
#
# How it works:
#   BUILDER_PREFIX and BUILDER_TAG default to empty, so this resolves to
#   "FROM builder AS builder-cache" — just an alias for the local stage above.
#   In CI, build-builder pushes the builder image, then build-runtime sets:
#     BUILDER_PREFIX=registry.example.com/group/project/  (note trailing slash)
#     BUILDER_TAG=:abc1234
#   which resolves to "FROM registry.example.com/group/project/builder:abc1234"
#   pulling the cached builder instead of rebuilding from source.
FROM ${BUILDER_PREFIX}builder${BUILDER_TAG} AS builder-cache

# ---- Runtime ----
FROM ${RUNTIME_IMAGE} AS runtime
RUN echo 'appuser:x:1000:1000::/home/appuser:/bin/sh' >> /etc/passwd && \
    echo 'appuser:x:1000:' >> /etc/group && \
    mkdir -p /home/appuser /config && chown 1000:1000 /home/appuser /config
USER 1000
ENV GRAUPEL_HEALTH_PORT=21401
COPY --from=builder-cache /build/target/release/graupel /usr/local/bin/graupel
COPY --from=builder-cache --chown=1000:1000 /build/config/ /config/
HEALTHCHECK --interval=2s --timeout=1s --start-period=30s --retries=3 \
  CMD graupel --health-check || exit 1
ENTRYPOINT ["graupel"]
