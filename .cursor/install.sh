#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# This script lives in `.cursor/`; the repo root is one directory up.
# Prefer git if available (handles symlinks / different layouts), otherwise fall back.
if command -v git >/dev/null 2>&1; then
  ROOT_DIR="$(git -C "$SCRIPT_DIR" rev-parse --show-toplevel)"
else
  ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
fi

have() { command -v "$1" >/dev/null 2>&1; }

SKIP_BUILD=0
if [[ "${1:-}" == "--skip-build" ]]; then
  SKIP_BUILD=1
fi

# If running outside the Docker image, best-effort install OS deps.
# (In some environments this script runs as a non-root user.)
if have apt-get; then
  export DEBIAN_FRONTEND=noninteractive
  SUDO=""

  if [[ "$(id -u)" -ne 0 ]]; then
    if have sudo; then
      SUDO="sudo"
    else
      echo "warning: skipping apt-get installs (not root and sudo not available)" >&2
    fi
  fi

  if [[ "$(id -u)" -eq 0 || -n "$SUDO" ]]; then
    $SUDO apt-get update
    $SUDO apt-get install -y --no-install-recommends \
      ca-certificates \
      curl \
      git \
      build-essential \
      pkg-config \
      libssl-dev \
      binaryen
    $SUDO rm -rf /var/lib/apt/lists/*
  fi
fi

# Sanity check we’re in the expected repo layout.
if [[ ! -d "$ROOT_DIR/crates/frontend" || ! -d "$ROOT_DIR/crates/backend" ]]; then
  echo "error: expected crates at $ROOT_DIR/crates (did you run from the repo checkout?)" >&2
  exit 1
fi

# If Rust isn't present, install it.
if ! have cargo || ! have rustup; then
  if ! have curl; then
    echo "error: curl is required to install rustup" >&2
    exit 1
  fi
  curl -fsSL https://sh.rustup.rs | sh -s -- -y
  # Source the cargo env file from wherever it was installed.
  # CARGO_HOME defaults to $HOME/.cargo but may be overridden (e.g., in Docker).
  # shellcheck disable=SC1090
  CARGO_ENV="${CARGO_HOME:-$HOME/.cargo}/env"
  if [[ -f "$CARGO_ENV" ]]; then
    source "$CARGO_ENV"
  else
    echo "warning: $CARGO_ENV not found; ensure cargo is in PATH" >&2
  fi
fi

# Ensure a sufficiently new toolchain for trunk/wasm tooling.
# (Some environments come with an older rustup default.)
MIN_RUST="1.83.0"
CURRENT_RUST="$(rustc -V | awk '{print $2}')"
if [[ "$(printf '%s\n' "$CURRENT_RUST" "$MIN_RUST" | sort -V | head -n1)" != "$MIN_RUST" ]]; then
  rustup toolchain install stable
  rustup default stable
fi

rustup target add wasm32-unknown-unknown

if ! have trunk; then
  cargo install trunk --locked
fi

# Trunk uses wasm-bindgen; installing the CLI avoids toolchain surprises.
if ! have wasm-bindgen; then
  cargo install wasm-bindgen-cli --locked
fi

# Pre-fetch deps for faster subsequent builds.
cargo fetch

if [[ "$SKIP_BUILD" -eq 1 ]]; then
  exit 0
fi

# Build the frontend once, then avoid rebuilding it from backend's build.rs.
pushd "$ROOT_DIR/crates/frontend" >/dev/null
env -u NO_COLOR trunk build --release
popd >/dev/null

SKIP_FRONTEND_BUILD=1 cargo check -p backend
