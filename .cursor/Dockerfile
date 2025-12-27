FROM rust:1.85-bookworm

ENV DEBIAN_FRONTEND=noninteractive

# System deps commonly needed by this repo:
# - libssl-dev/pkg-config: native-tls (reqwest/opentelemetry) builds
# - binaryen: provides wasm-opt (used by trunk in release builds)
# - clang/lld: helpful for some crates/tooling
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    git \
    build-essential \
    pkg-config \
    libssl-dev \
    binaryen \
    clang \
    lld \
  && rm -rf /var/lib/apt/lists/*

# Frontend build tooling required by `crates/backend/build.rs`
RUN rustup target add wasm32-unknown-unknown
RUN cargo install trunk --locked
RUN cargo install wasm-bindgen-cli --locked

WORKDIR /workspace
